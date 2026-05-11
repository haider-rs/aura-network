use anchor_client::anchor_lang::AccountDeserialize;
use anchor_client::{Client, Cluster, Program};
use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use log::{error, info, warn};
use solana_sdk::{
    commitment_config::CommitmentConfig,
    pubkey::Pubkey,
    signature::{read_keypair_file, Keypair, Signer},
};
use std::rc::Rc;
use std::str::FromStr;

// q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr
const PROGRAM_ID: &str = "q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr";
#[derive(Parser, Debug)]
#[command(author, version, about = "Aura on-chain task registry CLI")]
struct Args {
    #[arg(short, long, default_value = "localnet")]
    cluster: String,
    #[arg(short, long, default_value = "~/.config/solana/id.json")]
    wallet: String,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Init,

    /// Create a slot-based trigger task
    CreateSlotTask {
        #[arg(short, long)]
        trigger_slot: u64,
        #[arg(short, long)]
        recipient: String,
        #[arg(short, long, default_value_t = 1_000_000_000)]
        amount: u64,
    },

    /// Create an account state trigger task
    CreateAccountTask {
        #[arg(short, long, help = "Account to monitor")]
        monitored_account: String,
        #[arg(short = 'c', long, help = "Condition type: above or below")]
        condition_type: String,
        #[arg(short = 't', long, help = "Balance threshold in lamports")]
        threshold: u64,
        #[arg(short, long)]
        recipient: String,
        #[arg(short, long, default_value_t = 1_000_000_000)]
        amount: u64,
    },

    Status,
    ListNodes,
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();

    // Setup Solana client cluster
    let cluster = match args.cluster.as_str() {
        "devnet" => Cluster::Devnet,
        "testnet" => Cluster::Testnet,
        "mainnet" => Cluster::Mainnet,
        "localnet" => Cluster::Localnet,
        url => Cluster::Custom(url.to_string(), url.to_string()),
    };

    // Load wallet keypair
    let payer = read_keypair_file(
        &args
            .wallet
            .replace('~', &dirs::home_dir().unwrap().to_string_lossy()),
    )
    .map_err(|e| anyhow!("{:?}", e))?;

    info!("Wallet: {}", payer.pubkey());
    info!("Cluster: {}\n", args.cluster);

    // Setup Anchor client
    let client = Client::new_with_options(cluster, Rc::new(payer), CommitmentConfig::processed());
    let program_id = PROGRAM_ID.parse::<Pubkey>()?;
    let program = client.program(program_id)?;

    // Derive registry PDA
    let (registry_pda, _) = Pubkey::find_program_address(&[b"registry"], &program_id);

    // Execute command
    match args.command {
        Commands::Init => {
            info!("Initializing Aura registry...");

            // Check if already initialized
            let Err(_) = program.account::<aura_contract::Registry>(registry_pda) else {
                info!("Registry already initialized at: {}", registry_pda);
                return Ok(());
            };

            let tx = program
                .request()
                .accounts(aura_contract::accounts::InitializeRegistry {
                    registry: registry_pda,
                    authority: program.payer(),
                    system_program: solana_sdk::system_program::ID,
                })
                .args(aura_contract::instruction::InitializeRegistry {})
                .send()?;

            info!("Registry initialized!");
            info!("Registry PDA: {}", registry_pda);
            info!("Transaction: {}", tx);
        }

        Commands::CreateSlotTask {
            trigger_slot,
            recipient,
            amount,
        } => {
            info!("Creating SLOT-based trigger task");
            info!("Trigger slot: {}", trigger_slot);
            info!("Recipient: {}", recipient);
            info!(
                "Amount: {} lamports ({} SOL)",
                amount,
                amount as f64 / 1_000_000_000.0
            );

            // Parse recipient
            let recipient_pubkey = Pubkey::from_str(&recipient)?;

            // Get current slot to validate trigger
            let current_slot = program.rpc().get_slot()?;
            if trigger_slot <= current_slot {
                return Err(anyhow::anyhow!(
                    "Trigger slot must be in the future. Current: {}, Trigger: {}",
                    current_slot,
                    trigger_slot
                ));
            }

            let slots_until_trigger = trigger_slot - current_slot;
            let estimated_minutes = (slots_until_trigger as f64 * 0.4) / 60.0; // ~0.4s per slot

            info!("Current slot: {}", current_slot);
            info!(
                "Will trigger in ~{:.1} minutes ({} slots)",
                estimated_minutes, slots_until_trigger
            );

            // Check registry
            let registry = check_registry(&program, registry_pda)?;

            // Create trigger
            let trigger = aura_contract::Trigger::Slot(trigger_slot);

            create_task(&program, registry, trigger, recipient_pubkey, amount)?;
        }

        Commands::CreateAccountTask {
            monitored_account,
            condition_type,
            threshold,
            recipient,
            amount,
        } => {
            info!("Creating ACCOUNT STATE trigger task");
            info!("Monitored account: {}", monitored_account);
            info!("Condition: balance {} {}", condition_type, threshold);
            info!("Recipient: {}", recipient);
            info!(
                "Amount: {} lamports ({} SOL)",
                amount,
                amount as f64 / 1_000_000_000.0
            );

            // Parse addresses
            let monitored_pubkey = Pubkey::from_str(&monitored_account)?;
            let recipient_pubkey = Pubkey::from_str(&recipient)?;

            // Parse condition type
            let condition = match condition_type.to_lowercase().as_str() {
                "above" => aura_contract::ConditionType::BalanceAbove,
                "below" => aura_contract::ConditionType::BalanceBelow,
                _ => {
                    return Err(anyhow!("Invalid condition type. Use 'above' or 'below'"));
                }
            };

            info!("Threshold: {} SOL", threshold as f64 / 1_000_000_000.0);

            // Check current balance
            let current_balance = program.rpc().get_balance(&monitored_pubkey)?;
            info!(
                "Current balance: {} SOL",
                current_balance as f64 / 1_000_000_000.0
            );

            match condition {
                aura_contract::ConditionType::BalanceAbove => {
                    if current_balance > threshold {
                        warn!("Condition already met! Task will execute immediately.");
                    } else {
                        info!(
                            "Condition not yet met. Will trigger when balance exceeds {} SOL",
                            threshold as f64 / 1_000_000_000.0
                        );
                    }
                }
                aura_contract::ConditionType::BalanceBelow => {
                    if current_balance < threshold {
                        warn!("Condition already met! Task will execute immediately.");
                    } else {
                        info!(
                            "Condition not yet met. Will trigger when balance falls below {} SOL",
                            threshold as f64 / 1_000_000_000.0
                        );
                    }
                }
            }

            // Check registry
            let registry = check_registry(&program, registry_pda)?;

            // Create trigger
            let trigger = aura_contract::Trigger::AccountState {
                account: monitored_pubkey,
                condition_type: condition,
                threshold,
            };

            create_task(&program, registry, trigger, recipient_pubkey, amount)?;
        }

        Commands::Status => {
            info!("Aura Registry Status\n");

            match program.account::<aura_contract::Registry>(registry_pda) {
                Ok(registry) => {
                    info!("Registry Address: {}", registry_pda);
                    info!("Authority: {}", registry.authority);
                    info!("Total Tasks Created: {}", registry.task_counter);
                    info!("Total Nodes Registered: {}", registry.total_nodes);
                }
                Err(_) => {
                    error!("Registry not initialized");
                    info!("Run: aura-client init");
                }
            }
        }

        Commands::ListNodes => {
            info!("Registered Nodes\n");
            let registry = match program.account::<aura_contract::Registry>(registry_pda) {
                Ok(r) => r,
                Err(_) => {
                    error!("Registry not initialized");
                    return Ok(());
                }
            };

            if registry.total_nodes == 0 {
                info!("No nodes registered yet.");
                return Ok(());
            }

            let node_accounts = fetch_node_account_data(&program, &program_id)?;

            info!("Total: {} nodes\n", node_accounts.len());

            for (i, (pubkey, node)) in node_accounts.iter().enumerate() {
                info!("Node #{}", i + 1);
                info!("Address: {}", pubkey);
                info!(
                    "Status: {}",
                    if node.is_active { "Active" } else { "Inactive" }
                );
                info!(
                    "Staked: {} SOL",
                    node.staked_amount as f64 / 1_000_000_000.0
                );
                info!("Active Tasks: {}", node.active_tasks_count);
                info!("Completed Tasks: {}", node.tasks_completed);
                info!(
                    "Total Rewards: {} SOL",
                    node.rewards_earned as f64 / 1_000_000_000.0
                );
                info!("Registered at Slot: {}", node.registered_at);
                info!("");
            }
        }
    }

    Ok(())
}

// Helper function to check registry status
fn check_registry<C: std::ops::Deref<Target = impl Signer> + Clone>(
    program: &Program<C>,
    registry_pda: Pubkey,
) -> Result<aura_contract::Registry> {
    let registry = match program.account::<aura_contract::Registry>(registry_pda) {
        Ok(r) => r,
        Err(_) => {
            return Err(anyhow::anyhow!(
                "Registry not initialized. Run 'init' command first."
            ));
        }
    };

    info!("Total nodes registered: {}", registry.total_nodes);

    if registry.total_nodes == 0 {
        warn!("Warning: No nodes registered. Task will be created but won't execute until a node registers.");
    }

    Ok(registry)
}

// Helper function to create a task with any trigger type
fn create_task<C: std::ops::Deref<Target = impl Signer> + Clone>(
    program: &Program<C>,
    _registry: aura_contract::Registry,
    trigger: aura_contract::Trigger,
    recipient: Pubkey,
    amount: u64,
) -> Result<()> {
    let program_id = program.id();
    let (registry_pda, _) = Pubkey::find_program_address(&[b"registry"], &program_id);
    let (escrow_pda, _) = Pubkey::find_program_address(&[b"escrow"], &program_id);

    // Create a new task account
    let task_keypair = Keypair::new();

    // Fetch all node accounts to pass as remaining_accounts
    let node_accounts = fetch_node_accounts(program, &program_id)?;

    info!(
        "Found {} active nodes for load balancing",
        node_accounts.len()
    );

    let mut request = program
        .request()
        .accounts(aura_contract::accounts::CreateTask {
            registry: registry_pda,
            task_account: task_keypair.pubkey(),
            creator: program.payer(),
            escrow_account: escrow_pda,
            system_program: solana_sdk::system_program::ID,
        })
        .args(aura_contract::instruction::CreateTask {
            trigger, // Pass the trigger enum directly
            task_type: aura_contract::TaskType::Transfer,
            recipient,
            amount,
        })
        .signer(&task_keypair);

    // Add all node accounts as remaining accounts for load balancing
    for node_account in node_accounts {
        request = request.accounts(anchor_client::solana_sdk::instruction::AccountMeta::new(
            node_account,
            false,
        ));
    }

    let tx = request.send()?;

    info!("Task created successfully!");
    info!("Task account: {}", task_keypair.pubkey());
    info!("Escrow PDA: {}", escrow_pda);
    info!("Transaction: {}", tx);
    info!("A node will automatically execute this task when the trigger condition is met");

    Ok(())
}

// Helper function to fetch all node account addresses
fn fetch_node_accounts<C: std::ops::Deref<Target = impl Signer> + Clone>(
    program: &Program<C>,
    program_id: &Pubkey,
) -> Result<Vec<Pubkey>> {
    let accounts = program.rpc().get_program_accounts(program_id)?;

    let mut node_accounts = Vec::new();

    for (pubkey, account) in accounts {
        // Check if this is a NodeAccount by discriminator
        if account.data.len() >= 8 {
            // Try to deserialize as NodeAccount
            if let Ok(_node) = aura_contract::NodeAccount::try_deserialize(&mut &account.data[..]) {
                node_accounts.push(pubkey);
            }
        }
    }

    Ok(node_accounts)
}

// Helper function to fetch node account data with addresses
fn fetch_node_account_data<C: std::ops::Deref<Target = impl Signer> + Clone>(
    program: &Program<C>,
    program_id: &Pubkey,
) -> Result<Vec<(Pubkey, aura_contract::NodeAccount)>> {
    let accounts = program.rpc().get_program_accounts(program_id)?;

    let mut node_accounts = Vec::new();

    for (pubkey, account) in accounts {
        if account.data.len() >= 8 {
            if let Ok(node) = aura_contract::NodeAccount::try_deserialize(&mut &account.data[..]) {
                node_accounts.push((pubkey, node));
            }
        }
    }

    Ok(node_accounts)
}
