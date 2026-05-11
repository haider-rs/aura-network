use anchor_client::anchor_lang::AnchorDeserialize;
use anchor_client::solana_account_decoder::UiAccountEncoding;
use anchor_client::Cluster;
use anyhow::Result;
use aura_contract::ConditionType;
use aura_contract::TaskAccount;
use clap::Parser;
use log::{error, info, warn};
use sha2::{Digest, Sha256};
use solana_client::rpc_client::RpcClient;
use solana_client::rpc_config::RpcAccountInfoConfig;
use solana_client::rpc_config::RpcProgramAccountsConfig;
use solana_client::rpc_filter::Memcmp;
use solana_client::rpc_filter::RpcFilterType;
use solana_sdk::commitment_config::CommitmentConfig;
use solana_sdk::pubkey::Pubkey;
use solana_sdk::signature::Keypair;
use solana_sdk::signer::Signer;
use solana_sdk::transaction::Transaction;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

pub mod types;
pub use types::*;

const PROGRAM_ID: &str = "q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr";
const STAKE_AMOUNT: u64 = 100_000_000;

#[derive(Clone, Debug)]
struct TaskWithPubkey {
    pubkey: Pubkey,
    task: Task,
}

struct InternalNodeState {
    node_keypair: Keypair,
    pending_tasks: HashMap<u64, TaskWithPubkey>,
    last_processed_slot: u64,
    is_registered: bool,
    stake_amount: u64,
}

#[derive(Parser, Debug)]
#[command(author, version, about = "Aura on-chain task execution node")]
struct Args {
    #[arg(
        short,
        long,
        default_value = "localnet",
        help = "Solana cluster: localnet, devnet, testnet, mainnet, or custom RPC URL"
    )]
    cluster: String,

    #[arg(
        short,
        long,
        default_value = "~/.config/solana/node-keypair.json",
        help = "Full path to the node keypair JSON file"
    )]
    keypair_path: String,
}

fn expand_tilde(path: &str) -> PathBuf {
    if path.starts_with("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            let mut home_path = PathBuf::from(home);
            home_path.push(&path[2..]);
            return home_path;
        }
    } else if path == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(path)
}

fn read_keypair_from_file(path: &str) -> Result<Keypair> {
    let expanded_path = expand_tilde(path);
    let mut file = File::open(&expanded_path).map_err(|e| {
        anyhow::anyhow!("Failed to open keypair file at {:?}: {}", expanded_path, e)
    })?;

    let mut contents = String::new();
    file.read_to_string(&mut contents)?;

    let bytes: Vec<u8> = serde_json::from_str(&contents)?;
    let keypair = Keypair::try_from(&bytes[..])?;

    Ok(keypair)
}

fn cluster_to_url(cluster_str: &str) -> String {
    let cluster = match cluster_str {
        "devnet" => Cluster::Devnet,
        "testnet" => Cluster::Testnet,
        "mainnet" => Cluster::Mainnet,
        "localnet" => Cluster::Localnet,
        url => Cluster::Custom(url.to_string(), url.to_string()),
    };

    cluster.url().to_string()
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args = Args::parse();

    let rpc_url = cluster_to_url(&args.cluster);

    info!("Starting Aura Task Execution Node");
    info!("Cluster: {}", args.cluster);
    info!("RPC URL: {}", rpc_url);

    let client = RpcClient::new(rpc_url);
    let node_keypair = read_keypair_from_file(&args.keypair_path)?;

    info!("Node pubkey: {}", node_keypair.pubkey());

    let mut node_state = InternalNodeState {
        node_keypair,
        pending_tasks: HashMap::new(),
        last_processed_slot: 0,
        is_registered: false,
        stake_amount: STAKE_AMOUNT,
    };

    register_node_with_stake(&mut node_state, &client).await?;

    let mut task_check_interval = tokio::time::interval(Duration::from_secs(5));

    info!("Node started and registered! Monitoring for assigned tasks...\n");

    loop {
        tokio::select! {
            _ = task_check_interval.tick() => {
                if node_state.is_registered {
                    if let Err(e) = poll_and_execute_tasks(&mut node_state, &client).await {
                        error!("Error in task polling: {}", e);
                    }
                }
            }
        }
    }
}

async fn register_node_with_stake(
    node_state: &mut InternalNodeState,
    client: &RpcClient,
) -> Result<()> {
    info!(
        "Registering node with {} lamports stake...",
        node_state.stake_amount
    );

    let program_id = Pubkey::from_str(PROGRAM_ID)?;
    let (registry_pda, _) = Pubkey::find_program_address(&[b"registry"], &program_id);
    let (node_pda, _) = Pubkey::find_program_address(
        &[b"node", node_state.node_keypair.pubkey().as_ref()],
        &program_id,
    );

    info!("Registry PDA: {}", registry_pda);
    info!("Node PDA: {}", node_pda);

    if client.get_account(&registry_pda).is_err() {
        info!("Initializing registry PDA...");
        let init_discriminator = instruction_discriminator("initialize_registry");

        let mut init_data = Vec::new();
        init_data.extend_from_slice(&init_discriminator);

        let init_accounts = vec![
            anchor_client::solana_sdk::instruction::AccountMeta::new(registry_pda, false),
            anchor_client::solana_sdk::instruction::AccountMeta::new(
                node_state.node_keypair.pubkey(),
                true,
            ),
            anchor_client::solana_sdk::instruction::AccountMeta::new_readonly(
                solana_sdk::system_program::id(),
                false,
            ),
        ];

        let init_instruction = anchor_client::solana_sdk::instruction::Instruction {
            program_id,
            accounts: init_accounts,
            data: init_data,
        };

        let recent_blockhash = client.get_latest_blockhash()?;
        let init_tx = Transaction::new_signed_with_payer(
            &[init_instruction],
            Some(&node_state.node_keypair.pubkey()),
            &[&node_state.node_keypair],
            recent_blockhash,
        );

        match client.send_and_confirm_transaction(&init_tx) {
            Ok(sig) => {
                info!("Registry initialized! Transaction: {}", sig);
            }
            Err(e) => {
                error!("Registry initialization failed: {}", e);
                return Err(e.into());
            }
        }

        tokio::time::sleep(Duration::from_millis(500)).await;
    } else {
        info!("Registry already initialized");
    }

    match client.get_account(&node_pda) {
        Ok(_) => {
            info!("Node already registered");
            node_state.is_registered = true;
            return Ok(());
        }
        Err(_) => {
            info!("Proceeding with node registration...");
        }
    }

    let discriminator = instruction_discriminator("register_node");

    let mut instruction_data = Vec::new();
    instruction_data.extend_from_slice(&discriminator);
    instruction_data.extend_from_slice(&node_state.stake_amount.to_le_bytes());

    let register_accounts = vec![
        anchor_client::solana_sdk::instruction::AccountMeta::new(registry_pda, false),
        anchor_client::solana_sdk::instruction::AccountMeta::new(node_pda, false),
        anchor_client::solana_sdk::instruction::AccountMeta::new(
            node_state.node_keypair.pubkey(),
            true,
        ),
        anchor_client::solana_sdk::instruction::AccountMeta::new_readonly(
            solana_sdk::system_program::id(),
            false,
        ),
    ];

    let register_instruction = anchor_client::solana_sdk::instruction::Instruction {
        program_id,
        accounts: register_accounts,
        data: instruction_data,
    };

    let recent_blockhash = client.get_latest_blockhash()?;
    let register_tx = Transaction::new_signed_with_payer(
        &[register_instruction],
        Some(&node_state.node_keypair.pubkey()),
        &[&node_state.node_keypair],
        recent_blockhash,
    );

    info!("Sending registration transaction...");
    match client.send_and_confirm_transaction(&register_tx) {
        Ok(sig) => {
            info!("Node PDA created!");
            info!("Transaction: {}", sig);
        }
        Err(e) => {
            error!("Node registration failed: {}", e);
            return Err(e.into());
        }
    }

    tokio::time::sleep(Duration::from_millis(500)).await;

    info!("Transferring stake to node PDA...");
    let transfer_instruction = solana_sdk::system_instruction::transfer(
        &node_state.node_keypair.pubkey(),
        &node_pda,
        node_state.stake_amount,
    );

    let recent_blockhash = client.get_latest_blockhash()?;
    let transfer_tx = Transaction::new_signed_with_payer(
        &[transfer_instruction],
        Some(&node_state.node_keypair.pubkey()),
        &[&node_state.node_keypair],
        recent_blockhash,
    );

    match client.send_and_confirm_transaction(&transfer_tx) {
        Ok(sig) => {
            info!("Stake transferred!");
            info!("Transaction: {}", sig);
            info!(
                "Staked: {} SOL",
                node_state.stake_amount as f64 / 1_000_000_000.0
            );
            node_state.is_registered = true;
        }
        Err(e) => {
            error!("Stake transfer failed: {}", e);
            return Err(e.into());
        }
    }

    Ok(())
}

async fn poll_and_execute_tasks(
    node_state: &mut InternalNodeState,
    client: &RpcClient,
) -> Result<()> {
    let current_slot = client.get_slot()?;
    node_state.last_processed_slot = current_slot;

    fetch_assigned_tasks(node_state, client).await?;

    let mut tasks_to_execute = Vec::new();

    for (task_id, task_with_pubkey) in &node_state.pending_tasks {
        if task_with_pubkey.task.status != TaskStatus::Pending {
            continue;
        }

        // FIXED: Check trigger condition based on trigger type
        let trigger_met = match &task_with_pubkey.task.trigger {
            Trigger::Slot(trigger_slot) => {
                let is_ready = current_slot >= *trigger_slot; // FIXED: Dereference correctly
                if is_ready {
                    info!(
                        "Task {} SLOT trigger ready! (current: {}, trigger: {})",
                        task_id, current_slot, trigger_slot
                    );
                } else {
                    info!(
                        "Task {} waiting... (current: {}, trigger: {}, remaining: {} slots)",
                        task_id,
                        current_slot,
                        trigger_slot,
                        trigger_slot.saturating_sub(current_slot)
                    );
                }
                is_ready
            }
            Trigger::AccountState {
                account,
                condition_type,
                threshold,
            } => {
                // FIXED: Borrow account with &
                match client.get_balance(account) {
                    Ok(balance) => {
                        let condition_met = match condition_type {
                            ConditionType::BalanceAbove => balance > *threshold, // FIXED: Dereference
                            ConditionType::BalanceBelow => balance < *threshold, // FIXED: Dereference
                        };

                        if condition_met {
                            info!(
                                "Task {} ACCOUNT STATE trigger ready! (balance: {} SOL, {:?} {} SOL)",
                                task_id,
                                balance as f64 / 1_000_000_000.0,
                                condition_type,
                                *threshold as f64 / 1_000_000_000.0  // FIXED: Dereference
                            );
                        } else {
                            info!(
                                "Task {} account condition not met (balance: {} SOL, need: {:?} {} SOL)",
                                task_id,
                                balance as f64 / 1_000_000_000.0,
                                condition_type,
                                *threshold as f64 / 1_000_000_000.0  // FIXED: Dereference
                            );
                        }
                        condition_met
                    }
                    Err(e) => {
                        warn!(
                            "Failed to fetch balance for account {} in task {}: {}",
                            account, task_id, e
                        );
                        false
                    }
                }
            }
        };

        if trigger_met {
            tasks_to_execute.push(*task_id);
        }
    }

    for task_id in tasks_to_execute {
        if let Some(task_with_pubkey) = node_state.pending_tasks.get(&task_id) {
            let should_execute = match &task_with_pubkey.task.trigger {
                Trigger::Slot(trigger_slot) => {
                    let current = client.get_slot()?;
                    current >= *trigger_slot // FIXED: Dereference
                }
                Trigger::AccountState {
                    account,
                    condition_type,
                    threshold,
                } => {
                    if let Ok(balance) = client.get_balance(account) {
                        // FIXED: Borrow
                        match condition_type {
                            ConditionType::BalanceAbove => balance > *threshold, // FIXED: Dereference
                            ConditionType::BalanceBelow => balance < *threshold, // FIXED: Dereference
                        }
                    } else {
                        false
                    }
                }
            };

            if should_execute {
                execute_task(node_state, task_id, client).await?;
            } else {
                warn!(
                    "Skipping task {} - trigger condition changed before execution",
                    task_id
                );
            }
        }
    }

    Ok(())
}

async fn fetch_assigned_tasks(
    node_state: &mut InternalNodeState,
    client: &RpcClient,
) -> Result<()> {
    let program_id = Pubkey::from_str(PROGRAM_ID)?;
    let task_discriminator = account_discriminator("TaskAccount");

    let config = RpcProgramAccountsConfig {
        filters: Some(vec![RpcFilterType::Memcmp(Memcmp::new_raw_bytes(
            0,
            task_discriminator.to_vec(),
        ))]),
        account_config: RpcAccountInfoConfig {
            encoding: Some(UiAccountEncoding::Base64),
            data_slice: None,
            commitment: Some(CommitmentConfig::confirmed()),
            min_context_slot: None,
        },
        with_context: None,
        sort_results: None,
    };

    match client.get_program_accounts_with_config(&program_id, config) {
        Ok(accounts) => {
            let mut chain_task_ids = std::collections::HashSet::new();

            for (task_pubkey, account) in accounts {
                let mut data_slice: &[u8] = &account.data[8..];

                match TaskAccount::deserialize(&mut data_slice) {
                    Ok(task_account) => {
                        if let Some(assigned_node) = task_account.assigned_node {
                            if assigned_node == node_state.node_keypair.pubkey() {
                                chain_task_ids.insert(task_account.id);

                                if !node_state.pending_tasks.contains_key(&task_account.id)
                                    && task_account.status == TaskStatus::Pending
                                {
                                    let trigger_desc = match &task_account.trigger {
                                        Trigger::Slot(slot) => format!("Slot({})", slot),
                                        Trigger::AccountState {
                                            account,
                                            condition_type,
                                            threshold,
                                        } => format!(
                                            "AccountState(account={}, {:?}, {} SOL)",
                                            account,
                                            condition_type,
                                            *threshold as f64 / 1_000_000_000.0
                                        ),
                                    };

                                    info!(
                                            "New task assigned: id={}, pubkey={}, trigger={}, amount={} lamports",
                                            task_account.id, task_pubkey, trigger_desc, task_account.amount
                                        );
                                }

                                // FIXED: Use trigger field
                                let task = Task {
                                    id: task_account.id,
                                    creator: task_account.creator,
                                    trigger: task_account.trigger.clone(), // FIXED
                                    task_type: task_account.task_type,
                                    recipient: task_account.recipient,
                                    amount: task_account.amount,
                                    status: task_account.status,
                                    created_at: task_account.created_at,
                                    assigned_node: task_account.assigned_node,
                                    executor: task_account.executor,
                                    executed_at: task_account.executed_at,
                                };

                                node_state.pending_tasks.insert(
                                    task.id,
                                    TaskWithPubkey {
                                        pubkey: task_pubkey,
                                        task,
                                    },
                                );
                            }
                        }
                    }
                    Err(e) => {
                        error!("Failed to deserialize task: {}", e);
                    }
                }
            }

            let removed: Vec<u64> = node_state
                .pending_tasks
                .keys()
                .filter(|id| !chain_task_ids.contains(id))
                .copied()
                .collect();

            for task_id in removed {
                info!("Task {} completed/removed", task_id);
                node_state.pending_tasks.remove(&task_id);
            }
        }
        Err(e) => {
            error!("Failed to fetch tasks: {}", e);
        }
    }

    Ok(())
}

async fn execute_task(
    node_state: &mut InternalNodeState,
    task_id: u64,
    client: &RpcClient,
) -> Result<()> {
    if let Some(task_with_pubkey) = node_state.pending_tasks.get_mut(&task_id) {
        info!("Executing task {}...", task_id);
        info!("Task account pubkey: {}", task_with_pubkey.pubkey);
        info!("Recipient: {}", task_with_pubkey.task.recipient);

        // Final validation before execution
        let validation_passed = match &task_with_pubkey.task.trigger {
            Trigger::Slot(trigger_slot) => {
                let current_slot = client.get_slot()?;
                if current_slot < *trigger_slot {
                    // FIXED: Dereference
                    warn!(
                        "ABORT: Slot trigger not reached! Current: {}, Trigger: {}. WOULD BE SLASHED!",
                        current_slot, trigger_slot
                    );
                    return Ok(());
                }
                true
            }
            Trigger::AccountState {
                account,
                condition_type,
                threshold,
            } => {
                let balance = client.get_balance(account)?; // FIXED: Borrow
                let condition_met = match condition_type {
                    ConditionType::BalanceAbove => balance > *threshold, // FIXED: Dereference
                    ConditionType::BalanceBelow => balance < *threshold, // FIXED: Dereference
                };

                if !condition_met {
                    warn!(
                        "ABORT: Account condition not met! Balance: {} SOL, {:?} {} SOL. WOULD BE SLASHED!",
                        balance as f64 / 1_000_000_000.0,
                        condition_type,
                        *threshold as f64 / 1_000_000_000.0  // FIXED: Dereference
                    );
                    return Ok(());
                }
                true
            }
        };

        if !validation_passed {
            return Ok(());
        }

        let program_id = Pubkey::from_str(PROGRAM_ID)?;

        let (registry_pda, _) = Pubkey::find_program_address(&[b"registry"], &program_id);
        let task_pubkey = task_with_pubkey.pubkey;
        let (node_pda, _) = Pubkey::find_program_address(
            &[b"node", node_state.node_keypair.pubkey().as_ref()],
            &program_id,
        );
        let (escrow_pda, _) = Pubkey::find_program_address(&[b"escrow"], &program_id);

        let discriminator = instruction_discriminator("execute_task");
        let mut instruction_data = Vec::new();
        instruction_data.extend_from_slice(&discriminator);
        instruction_data.extend_from_slice(&task_id.to_le_bytes());

        let mut accounts = vec![
            anchor_client::solana_sdk::instruction::AccountMeta::new_readonly(registry_pda, false),
            anchor_client::solana_sdk::instruction::AccountMeta::new(task_pubkey, false),
            anchor_client::solana_sdk::instruction::AccountMeta::new(node_pda, false),
            anchor_client::solana_sdk::instruction::AccountMeta::new(
                node_state.node_keypair.pubkey(),
                true,
            ),
            anchor_client::solana_sdk::instruction::AccountMeta::new(escrow_pda, false),
            anchor_client::solana_sdk::instruction::AccountMeta::new(
                task_with_pubkey.task.recipient,
                false,
            ),
            anchor_client::solana_sdk::instruction::AccountMeta::new_readonly(
                solana_sdk::system_program::id(),
                false,
            ),
        ];

        // FIXED: Add monitored account to remaining_accounts for AccountState triggers
        if let Trigger::AccountState { account, .. } = &task_with_pubkey.task.trigger {
            accounts.push(anchor_client::solana_sdk::instruction::AccountMeta::new(
                *account, // FIXED: Dereference Pubkey
                false,
            ));
        }

        let execute_instruction = anchor_client::solana_sdk::instruction::Instruction {
            program_id,
            accounts,
            data: instruction_data,
        };

        let recent_blockhash = client.get_latest_blockhash()?;
        let transaction = Transaction::new_signed_with_payer(
            &[execute_instruction],
            Some(&node_state.node_keypair.pubkey()),
            &[&node_state.node_keypair],
            recent_blockhash,
        );

        match client.send_and_confirm_transaction(&transaction) {
            Ok(signature) => {
                info!("Task {} executed successfully!", task_id);
                info!("Transaction: {}", signature);
                info!(
                    "Earned reward: ~{} SOL",
                    (task_with_pubkey.task.amount as f64 * 0.05) / 1_000_000_000.0
                );

                task_with_pubkey.task.status = TaskStatus::Executed;
                task_with_pubkey.task.executor = Some(node_state.node_keypair.pubkey());
                task_with_pubkey.task.executed_at = Some(client.get_slot()?);
            }
            Err(e) => {
                error!("Task {} execution failed: {}", task_id, e);

                if e.to_string().contains("TriggerNotReached") {
                    warn!("NODE WAS SLASHED! 50% of stake lost!");
                    warn!("Reason: Trigger condition not met");
                    node_state.is_registered = false;
                }

                task_with_pubkey.task.status = TaskStatus::Failed;
            }
        }
    }

    Ok(())
}

fn account_discriminator(name: &str) -> [u8; 8] {
    let mut hasher = Sha256::new();
    hasher.update(format!("account:{}", name).as_bytes());
    let result = hasher.finalize();
    let mut discriminator = [0u8; 8];
    discriminator.copy_from_slice(&result[..8]);
    discriminator
}

fn instruction_discriminator(name: &str) -> [u8; 8] {
    let mut hasher = Sha256::new();
    hasher.update(format!("global:{}", name).as_bytes());
    let result = hasher.finalize();
    let mut d = [0u8; 8];
    d.copy_from_slice(&result[..8]);
    d
}
