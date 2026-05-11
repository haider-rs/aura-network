# Aura Network

Aura Network is a decentralized task execution system built on Solana that enables automated on-chain operations through various trigger mechanisms.

## Overview

Aura Network consists of four main components:

- **Client** - CLI tool to interact with the Aura smart contract
- **Node** - Aura execution node that monitors Solana blockchain for tasks and executes them on-chain
- **Programs** - Smart contract (`aura_contract`) that manages task definitions and execution
- **App** - Frontend application for user interaction

## Architecture

The system works by allowing users to create tasks on chain, which are stored on-chain via the smart contract. A Aura node from the network is assigned that task and once the trigger it reached the task is executed on chain.

## Getting Started

### Prerequisites

- Rust and Cargo installed
- Solana CLI tools
- Node keypair file (default: `~/.config/solana/node-keypair.json`)

### Installation

Clone the repository:
```bash
git clone https://github.com/haider-rs/aura-network.git
cd aura-network
```

Build the project:
```bash
cargo build --release
```

## Usage

### Node Operation

The Aura node monitors the Solana blockchain for tasks and executes them when trigger conditions are met.

#### Running the Node

```bash
cargo run --bin aura-node -- --cluster devnet 
```

#### Node Arguments

```bash
cargo run --bin aura-node -- [OPTIONS]
```

**Options:**
- `-c, --cluster <CLUSTER>` - Solana cluster to connect to
  - Options: `localnet`, `devnet`, `testnet`, `mainnet`, or custom RPC URL
  - Default: `localnet`
- `-k, --keypair-path <PATH>` - Full path to the node keypair JSON file
  - Default: `~/.config/solana/node-keypair.json`

**Example:**
```bash
cargo run --bin aura-node -- --cluster devnet --keypair-path /path/to/your/keypair.json
```

### Client Operations

The client provides a CLI interface to interact with the Aura smart contract.

#### Initialize the Contract

```bash
cargo run --bin aura-client -- --cluster devnet init
```

#### Create Tasks

##### Slot-Based Task

Create a task that executes when a specific slot is reached:

```bash
cargo run --bin aura-client -- --cluster devnet create-slot-task \
  --recipient Jby2YdAi16fXhWGWFmh6xCh2LforsgMK6LbkrY25Ca1 \
  --trigger-slot 1100 \
  --amount 1000000000
```

**Parameters:**
- `--recipient, -r` - Recipient wallet address
- `--trigger-slot, -t` - Target slot number for execution
- `--amount, -a` - Amount to transfer (in lamports, default: 1,000,000,000)

##### Account State Task

Create a task that executes based on account balance conditions:

```bash
cargo run --bin aura-client -- --cluster devnet create-account-task \
  --monitored-account 9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM \
  --condition-type above \
  --threshold 5000000000 \
  --recipient Jby2YdAi16fXhWGWFmh6xCh2LforsgMK6LbkrY25Ca1 \
  --amount 1000000000
```

**Parameters:**
- `--monitored-account, -m` - Account address to monitor
- `--condition-type, -c` - Condition type: `above` or `below`
- `--threshold, -t` - Balance threshold in lamports
- `--recipient, -r` - Recipient wallet address
- `--amount, -a` - Amount to transfer (in lamports, default: 1,000,000,000)

#### Check Status and List Nodes

```bash
# Check system status
cargo run --bin aura-client -- --cluster devnet status

# List active nodes
cargo run --bin aura-client -- --cluster devnet list-nodes
```

## Client Commands Reference

| Command | Description |
|---------|-------------|
| `init` | Initialize the Aura contract |
| `create-slot-task` | Create a slot-based trigger task |
| `create-account-task` | Create an account state trigger task |
| `status` | Check system status |
| `list-nodes` | List active nodes in the network |

## Examples

### Complete Workflow Example

1. **Initialize the contract:**
   ```bash
   cargo run --bin aura-client -- --cluster devnet init
   ```

2. **Start an Aura node:**
   ```bash
   cargo run --bin aura-node -- --cluster devnet
   ```

3. **Create a slot-based task:**
   ```bash
   cargo run --bin aura-client -- --cluster devnet create-slot-task \
     --recipient Jby2YdAi16fXhWGWFmh6xCh2LforsgMK6LbkrY25Ca1 \
     --trigger-slot 1100
   ```

4. **Monitor the node logs** to see task execution when the trigger slot is reached.

## Development

### Project Structure

```
aura-network/
├── client/          # CLI client application
├── node/           # Aura execution node
├── programs/       # Smart contracts
│   └── aura_contract/
├── app/           # Frontend application
└── Cargo.toml     # Workspace configuration
```

### Building Individual Components

```bash
# Build the client
cargo build --bin aura-client

# Build the node
cargo build --bin aura-node

# Build the contract
anchor build
```

## Contributing

1. Fork the repository
2. Create your feature branch (`git checkout -b feature/amazing-feature`)
3. Commit your changes (`git commit -m 'Add some amazing feature'`)
4. Push to the branch (`git push origin feature/amazing-feature`)
5. Open a Pull Request

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

## Support

If you encounter any issues or have questions, please open an issue on GitHub.
