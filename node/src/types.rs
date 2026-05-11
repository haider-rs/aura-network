pub use aura_contract::{TaskStatus, TaskType, Trigger};
use serde::{Deserialize, Serialize};
use solana_sdk::pubkey::Pubkey;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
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

// TSS coordination messages (minimal P2P usage)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TssMessage {
    TriggerConfirmation {
        task_id: u64,
        current_slot: u64,
        shard_id: u8,
        node_id: Pubkey,
        signature: Vec<u8>,
    },
    ExecutionClaim {
        task_id: u64,
        executor: Pubkey,
        shard_id: u8,
    },
    ExecutionProof {
        task_id: u64,
        transaction_signature: String,
        proof: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
pub struct ShardConfig {
    pub shard_id: u8,
    pub threshold: usize,   // Min nodes needed for TSS consensus
    pub total_nodes: usize, // Total nodes in shard
    pub nodes: Vec<Pubkey>,
}

#[derive(Debug)]
pub struct NodeState {
    pub node_keypair: solana_sdk::signature::Keypair,
    pub shard_config: ShardConfig,
    pub pending_tasks: std::collections::HashMap<u64, Task>,
    pub tss_sessions: std::collections::HashMap<u64, TssSession>,
    pub last_processed_slot: u64,
}

#[derive(Debug, Clone)]
pub struct TssSession {
    pub task_id: u64,
    pub confirmations: Vec<(Pubkey, Vec<u8>)>, // node_id, signature
    pub consensus_reached: bool,
    pub selected_executor: Option<Pubkey>,
}

impl TssSession {
    pub fn new(task_id: u64) -> Self {
        Self {
            task_id,
            confirmations: Vec::new(),
            consensus_reached: false,
            selected_executor: None,
        }
    }

    pub fn add_confirmation(&mut self, node_id: Pubkey, signature: Vec<u8>) {
        self.confirmations.push((node_id, signature));
    }

    pub fn check_threshold(&mut self, threshold: usize) -> bool {
        if self.confirmations.len() >= threshold && !self.consensus_reached {
            self.consensus_reached = true;
            // Select random executor from confirmations
            if !self.confirmations.is_empty() {
                let idx = self.confirmations.len() % self.confirmations.len();
                self.selected_executor = Some(self.confirmations[idx].0);
            }
            true
        } else {
            false
        }
    }
}

// On-chain event structures
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskCreatedEvent {
    pub task_id: u64,
    pub creator: Pubkey,
    pub trigger_slot: u64,
    pub assigned_shard: u8,
    pub amount: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskExecutedEvent {
    pub task_id: u64,
    pub executor: Pubkey,
    pub executed_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeRegisteredEvent {
    pub node_pubkey: Pubkey,
    pub shard_id: u8,
}
