use anchor_lang::prelude::*;
use anchor_lang::system_program;

declare_id!("q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr");

// Minimum stake required for node registration (0.1 SOL)
const MIN_NODE_STAKE: u64 = 100_000_000;

#[program]
pub mod aura_contract {
    use super::*;

    pub fn initialize_registry(ctx: Context<InitializeRegistry>) -> Result<()> {
        let registry = &mut ctx.accounts.registry;
        registry.task_counter = 0;
        registry.total_nodes = 0;
        registry.authority = ctx.accounts.authority.key();

        msg!(
            "Registry initialized with authority: {}",
            registry.authority
        );
        Ok(())
    }

    pub fn register_node(ctx: Context<RegisterNode>, stake_amount: u64) -> Result<()> {
        require!(stake_amount >= MIN_NODE_STAKE, AuraError::InsufficientStake);

        let registry = &mut ctx.accounts.registry;
        let node = &mut ctx.accounts.node_account;

        node.node_pubkey = ctx.accounts.node_authority.key();
        node.is_active = true;
        node.tasks_completed = 0;
        node.rewards_earned = 0;
        node.registered_at = Clock::get()?.slot;
        node.staked_amount = stake_amount;
        node.active_tasks_count = 0;

        registry.total_nodes += 1;

        emit!(NodeRegistered {
            node_pubkey: node.node_pubkey,
            staked_amount: stake_amount,
        });

        msg!(
            "Node registered: {} with stake: {} lamports",
            node.node_pubkey,
            stake_amount
        );

        Ok(())
    }

    pub fn create_task(
        ctx: Context<CreateTask>,
        trigger: Trigger,
        task_type: TaskType,
        recipient: Pubkey,
        amount: u64,
    ) -> Result<()> {
        let registry = &mut ctx.accounts.registry;
        let task = &mut ctx.accounts.task_account;
        let clock = Clock::get()?;

        match &trigger {
            Trigger::Slot(slot) => {
                require!(*slot > clock.slot, AuraError::InvalidTriggerSlot);
            }
            Trigger::AccountState { .. } => {}
        }
        require!(registry.total_nodes > 0, AuraError::NoNodesAvailable);

        // Find node with least active tasks
        let assigned_node = find_least_loaded_node(&ctx.remaining_accounts)?;
        msg!("Assigned node: {}", assigned_node);

        // Increment active task count for assigned node
        if let Some(node_account_info) = ctx
            .remaining_accounts
            .iter()
            .find(|acc| acc.key() == assigned_node)
        {
            let mut node_data = node_account_info.try_borrow_mut_data()?;
            let mut node: NodeAccount = NodeAccount::try_deserialize(&mut &node_data[..])?;
            node.active_tasks_count += 1;

            // Serialize back
            let mut writer = &mut node_data[..];
            node.try_serialize(&mut writer)?;
        }

        task.id = registry.task_counter;
        task.creator = ctx.accounts.creator.key();
        task.trigger = trigger.clone();
        task.task_type = task_type;
        task.recipient = recipient;
        task.amount = amount;
        task.status = TaskStatus::Pending;
        task.created_at = clock.slot;
        task.assigned_node = Some(assigned_node);
        task.executor = None;
        task.executed_at = None;

        registry.task_counter += 1;

        // Transfer funds to escrow
        let cpi_context = CpiContext::new(
            ctx.accounts.system_program.to_account_info(),
            system_program::Transfer {
                from: ctx.accounts.creator.to_account_info(),
                to: ctx.accounts.escrow_account.to_account_info(),
            },
        );
        system_program::transfer(cpi_context, amount)?;

        let (trigger_type, trigger_value) = match &trigger {
            Trigger::Slot(slot) => ("Slot".to_string(), *slot),
            Trigger::AccountState { threshold, .. } => ("AccountState".to_string(), *threshold),
        };

        emit!(TaskCreated {
            task_id: task.id,
            creator: task.creator,
            trigger_type,
            trigger_value,
            assigned_node,
            amount,
        });

        msg!(
            "Task {} created, assigned to node: {}, trigger slot: {:?}",
            task.id,
            assigned_node,
            trigger
        );

        Ok(())
    }

    pub fn execute_task(ctx: Context<ExecuteTask>, task_id: u64) -> Result<()> {
        let task = &mut ctx.accounts.task_account;
        let executor_node = &mut ctx.accounts.executor_node;
        let clock = Clock::get()?;

        require!(
            task.status == TaskStatus::Pending,
            AuraError::TaskAlreadyExecuted
        );

        require!(
            task.assigned_node == Some(ctx.accounts.executor.key()),
            AuraError::NotAssignedNode
        );

        require!(
            ctx.accounts.recipient.key() == task.recipient,
            AuraError::InvalidRecipient
        );

        // Validate trigger based on type - much cleaner pattern matching!
        let trigger_valid = match &task.trigger {
            Trigger::Slot(trigger_slot) => clock.slot >= *trigger_slot,
            Trigger::AccountState {
                account,
                condition_type,
                threshold,
            } => {
                // Find the monitored account in remaining_accounts
                let monitored_account = ctx
                    .remaining_accounts
                    .iter()
                    .find(|acc| acc.key() == *account)
                    .ok_or(AuraError::MonitoredAccountNotProvided)?;

                validate_account_condition(monitored_account, condition_type, *threshold)?
            }
        };

        if !trigger_valid {
            // SLASHING
            task.status = TaskStatus::Failed;

            let slash_amount = executor_node.staked_amount / 2;
            let executor_key = ctx.accounts.executor.key();

            executor_node.staked_amount -= slash_amount;
            executor_node.is_active = false;
            executor_node.active_tasks_count = executor_node.active_tasks_count.saturating_sub(1);

            let node_seeds: &[&[u8]] =
                &[b"node", executor_key.as_ref(), &[ctx.bumps.executor_node]];
            let signer_seeds = &[node_seeds];

            let slash_transfer = CpiContext::new_with_signer(
                ctx.accounts.system_program.to_account_info(),
                system_program::Transfer {
                    from: ctx.accounts.executor_node.to_account_info(),
                    to: ctx.accounts.task_account.to_account_info(),
                },
                signer_seeds,
            );
            system_program::transfer(slash_transfer, slash_amount)?;

            emit!(NodeSlashed {
                node_pubkey: executor_key,
                task_id,
                slash_amount,
                reason: "Trigger condition not met".to_string(),
            });

            return Err(AuraError::TriggerNotReached.into());
        }

        // Successful execution
        task.status = TaskStatus::Executed;
        task.executor = Some(ctx.accounts.executor.key());
        task.executed_at = Some(clock.slot);

        let recipient_amount = task.amount * 98 / 100;
        let reward_amount = task.amount * 2 / 100;

        let escrow_seeds: &[&[u8]] = &[b"escrow".as_ref(), &[ctx.bumps.escrow_account]];
        let signer_seeds = &[escrow_seeds];

        let transfer_to_recipient = CpiContext::new_with_signer(
            ctx.accounts.system_program.to_account_info(),
            system_program::Transfer {
                from: ctx.accounts.escrow_account.to_account_info(),
                to: ctx.accounts.recipient.to_account_info(),
            },
            signer_seeds,
        );
        system_program::transfer(transfer_to_recipient, recipient_amount)?;

        let reward_transfer = CpiContext::new_with_signer(
            ctx.accounts.system_program.to_account_info(),
            system_program::Transfer {
                from: ctx.accounts.escrow_account.to_account_info(),
                to: ctx.accounts.executor.to_account_info(),
            },
            signer_seeds,
        );
        system_program::transfer(reward_transfer, reward_amount)?;
        msg!("Reward sent to node executor: {}", reward_amount);

        executor_node.tasks_completed += 1;
        executor_node.rewards_earned += reward_amount;
        executor_node.active_tasks_count = executor_node.active_tasks_count.saturating_sub(1);

        emit!(TaskExecuted {
            task_id,
            executor: ctx.accounts.executor.key(),
            executed_at: clock.slot,
        });

        msg!(
            "Task {} executed successfully by node {}",
            task_id,
            ctx.accounts.executor.key()
        );

        Ok(())
    }

    pub fn unregister_node(ctx: Context<UnregisterNode>) -> Result<()> {
        let node = &ctx.accounts.node_account;
        let registry = &mut ctx.accounts.registry;

        require!(node.active_tasks_count == 0, AuraError::NodeHasActiveTasks);

        registry.total_nodes -= 1;

        msg!("Node {} unregistered, stake returned", node.node_pubkey);

        Ok(())
    }
}

fn validate_account_condition(
    account_info: &AccountInfo,
    condition_type: &ConditionType,
    threshold: u64,
) -> Result<bool> {
    match condition_type {
        ConditionType::BalanceAbove => {
            let balance = account_info.lamports();
            Ok(balance > threshold)
        }
        ConditionType::BalanceBelow => {
            let balance = account_info.lamports();
            Ok(balance < threshold)
        }
    }
}

// Helper function to find least loaded node
fn find_least_loaded_node(remaining_accounts: &[AccountInfo]) -> Result<Pubkey> {
    let mut min_load = u64::MAX;
    let mut selected_node = None;

    for account_info in remaining_accounts {
        if let Ok(node) = NodeAccount::try_deserialize(&mut &account_info.data.borrow()[..]) {
            if node.is_active && node.active_tasks_count < min_load {
                min_load = node.active_tasks_count;
                selected_node = Some(node.node_pubkey);
            }
        }
    }

    selected_node.ok_or(AuraError::NoActiveNodes.into())
}

//////////////////////////////////////////////////
////////////////// INSTRUCTIONS //////////////////
//////////////////////////////////////////////////

#[derive(Accounts)]
pub struct RegisterNode<'info> {
    #[account(mut)]
    pub registry: Account<'info, Registry>,

    #[account(
        init,
        payer = node_authority,
        space = 8 + NodeAccount::INIT_SPACE,
        seeds = [b"node", node_authority.key().as_ref()],
        bump
    )]
    pub node_account: Account<'info, NodeAccount>,

    #[account(mut)]
    pub node_authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct InitializeRegistry<'info> {
    #[account(
        init,
        payer = authority,
        space = 8 + Registry::INIT_SPACE,
        seeds = [b"registry"],
        bump
    )]
    pub registry: Account<'info, Registry>,

    #[account(mut)]
    pub authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct CreateTask<'info> {
    #[account(mut)]
    pub registry: Account<'info, Registry>,

    #[account(
        init,
        payer = creator,
        space = 8 + TaskAccount::INIT_SPACE,
    )]
    pub task_account: Account<'info, TaskAccount>,

    #[account(mut)]
    pub creator: Signer<'info>,

    #[account(
        mut,
        seeds = [b"escrow"],
        bump
    )]
    pub escrow_account: SystemAccount<'info>,

    pub system_program: Program<'info, System>,
    // remaining_accounts: All NodeAccount PDAs for load balancing
}

#[derive(Accounts)]
pub struct ExecuteTask<'info> {
    #[account(
        seeds = [b"registry"],
        bump
    )]
    pub registry: Account<'info, Registry>,

    #[account(mut)]
    pub task_account: Account<'info, TaskAccount>,

    #[account(
        mut,
        seeds = [b"node", executor.key().as_ref()],
        bump
    )]
    pub executor_node: Account<'info, NodeAccount>,

    #[account(mut)]
    pub executor: Signer<'info>,

    #[account(
        mut,
        seeds = [b"escrow"],
        bump
    )]
    pub escrow_account: SystemAccount<'info>,

    /// CHECK: Recipient address validated against task.recipient
    #[account(mut)]
    pub recipient: AccountInfo<'info>,

    pub system_program: Program<'info, System>,
    // remaining_accounts: monitored account (if AccountState trigger)
}

#[derive(Accounts)]
pub struct UnregisterNode<'info> {
    #[account(mut)]
    pub registry: Account<'info, Registry>,

    #[account(
        mut,
        close = node_authority,
        seeds = [b"node", node_authority.key().as_ref()],
        bump
    )]
    pub node_account: Account<'info, NodeAccount>,

    #[account(mut)]
    pub node_authority: Signer<'info>,
    pub system_program: Program<'info, System>,
}

//////////////////////////////////////////////////
/////////////////// DATA TYPES ///////////////////
//////////////////////////////////////////////////

#[account]
#[derive(InitSpace)]
pub struct Registry {
    pub task_counter: u64,
    pub total_nodes: u64,
    pub authority: Pubkey,
}

#[account]
#[derive(InitSpace)]
pub struct NodeAccount {
    pub node_pubkey: Pubkey,
    pub is_active: bool,
    pub tasks_completed: u64,
    pub rewards_earned: u64,
    pub registered_at: u64,
    pub staked_amount: u64,
    pub active_tasks_count: u64,
}

#[account]
#[derive(InitSpace)]
pub struct TaskAccount {
    pub id: u64,
    pub creator: Pubkey,
    pub trigger: Trigger,
    pub task_type: TaskType,
    pub recipient: Pubkey,
    pub amount: u64,
    pub status: TaskStatus,
    pub created_at: u64,
    pub assigned_node: Option<Pubkey>,
    pub executor: Option<Pubkey>,
    pub executed_at: Option<u64>,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, InitSpace, Debug)]
pub enum Trigger {
    Slot(u64),
    AccountState {
        account: Pubkey,
        condition_type: ConditionType,
        threshold: u64,
    },
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, InitSpace, Debug)]
pub enum ConditionType {
    BalanceAbove,
    BalanceBelow,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, InitSpace, Debug)]
pub enum TaskType {
    Transfer,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, PartialEq, Eq, InitSpace, Debug)]
pub enum TaskStatus {
    Pending,
    Executed,
    Failed,
}

//////////////////////////////////////////////////
///////////////////// EVENTS /////////////////////
//////////////////////////////////////////////////

#[event]
pub struct NodeRegistered {
    pub node_pubkey: Pubkey,
    pub staked_amount: u64,
}

#[event]
pub struct TaskCreated {
    pub task_id: u64,
    pub creator: Pubkey,
    pub trigger_type: String,
    pub trigger_value: u64,
    pub assigned_node: Pubkey,
    pub amount: u64,
}

#[event]
pub struct TaskExecuted {
    pub task_id: u64,
    pub executor: Pubkey,
    pub executed_at: u64,
}

#[event]
pub struct NodeSlashed {
    pub node_pubkey: Pubkey,
    pub task_id: u64,
    pub slash_amount: u64,
    pub reason: String,
}

//////////////////////////////////////////////////
///////////////////// ERRORS /////////////////////
//////////////////////////////////////////////////

#[error_code]
pub enum AuraError {
    #[msg("Invalid trigger slot - must be in future")]
    InvalidTriggerSlot,

    #[msg("Task already executed")]
    TaskAlreadyExecuted,

    #[msg("Trigger slot not reached - slashing penalty applied")]
    TriggerNotReached,

    #[msg("Node is not assigned to this task")]
    NotAssignedNode,

    #[msg("Insufficient stake amount")]
    InsufficientStake,

    #[msg("No nodes available")]
    NoNodesAvailable,

    #[msg("No active nodes")]
    NoActiveNodes,

    #[msg("Node has active tasks - cannot unregister")]
    NodeHasActiveTasks,

    #[msg("Monitored account not provided in remaining_accounts")]
    MonitoredAccountNotProvided,

    #[msg("Recipient does not match task recipient")]
    InvalidRecipient,
}
