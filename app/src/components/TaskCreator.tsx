
import React, { useState, useEffect } from 'react';
import { useWallet } from '@solana/wallet-adapter-react';
import { Connection, PublicKey, Keypair, SystemProgram, TransactionInstruction, Transaction } from '@solana/web3.js';
import { BN } from '@coral-xyz/anchor';
import * as buffer from 'buffer';

const Buffer = buffer.Buffer;

interface TaskCreatorProps {
  connection: Connection | null;
  programId: string;
}

// Concatenate multiple Uint8Arrays
function concatTypedArrays(...arrays: Uint8Array[]): Uint8Array {
  const totalLength = arrays.reduce((acc, arr) => acc + arr.length, 0);
  const result = new Uint8Array(totalLength);
  let offset = 0;
  arrays.forEach(arr => {
    result.set(arr, offset);
    offset += arr.length;
  });
  return result;
}

const TaskCreator: React.FC<TaskCreatorProps> = ({ connection, programId }) => {
  const { publicKey, signTransaction } = useWallet();
  const [triggerType, setTriggerType] = useState<'slot' | 'accountState'>('slot');
  const [triggerSlot, setTriggerSlot] = useState('');
  const [monitoredAccount, setMonitoredAccount] = useState('');
  const [conditionType, setConditionType] = useState<'above' | 'below'>('above');
  const [threshold, setThreshold] = useState('');
  const [recipient, setRecipient] = useState('');
  const [amount, setAmount] = useState('');
  const [status, setStatus] = useState('');
  const [statusType, setStatusType] = useState<'success' | 'error' | 'loading'>('success');
  const [currentSlot, setCurrentSlot] = useState(0);

  // Fetch and update current slot periodically
  useEffect(() => {
    if (connection) {
      const updateSlot = async () => {
        try {
          const slot = await connection.getSlot();
          setCurrentSlot(slot);
        } catch (error) {
          console.error('Failed to fetch current slot:', error);
        }
      };
      updateSlot();
      const interval = setInterval(updateSlot, 10000);
      return () => clearInterval(interval);
    }
  }, [connection]);

  // Validate form inputs
  const isFormValid = () => {
    if (!publicKey || !connection || !recipient || !amount) return false;

    if (triggerType === 'slot') {
      return triggerSlot && parseInt(triggerSlot) > 0;
    } else {
      return monitoredAccount && threshold && parseFloat(threshold) > 0;
    }
  };

  const isValidPublicKey = (key: string): boolean => {
    try {
      new PublicKey(key);
      return true;
    } catch {
      return false;
    }
  };

  // Discriminator for create_task instruction
  const CREATE_TASK_DISCRIMINATOR = [194, 80, 6, 180, 232, 127, 48, 171];

  // Serialize u64 in little-endian format
  const serializeU64 = (value: number | BN): Uint8Array => {
    const buffer = new Uint8Array(8);
    const bn = typeof value === 'number' ? new BN(value) : value;
    const bytes = bn.toArray('le', 8);
    for (let i = 0; i < 8; i++) {
      buffer[i] = bytes[i] || 0;
    }
    return buffer;
  };

  // Serialize trigger enum
  const serializeTrigger = (triggerData: any): Uint8Array => {
    if (triggerData.slot !== undefined) {
      // Slot variant (0)
      const variant = new Uint8Array([0]);
      const slotBytes = serializeU64(triggerData.slot);
      return concatTypedArrays(variant, slotBytes);
    } else {
      // AccountState variant (1)
      const variant = new Uint8Array([1]);
      const accountBytes = triggerData.accountState.account.toBytes();
      const conditionByte = new Uint8Array([
        triggerData.accountState.conditionType.balanceAbove !== undefined ? 0 : 1
      ]);
      const thresholdBytes = serializeU64(triggerData.accountState.threshold);
      return concatTypedArrays(variant, accountBytes, conditionByte, thresholdBytes);
    }
  };

  // Main function to create task
  const createTask = async () => {
    if (!connection || !publicKey || !signTransaction) {
      setStatus('Wallet not connected');
      setStatusType('error');
      return;
    }

    try {
      setStatus('Creating task...');
      setStatusType('loading');

      // Validate amount
      const amountLamports = parseInt(amount);
      if (!amountLamports || amountLamports <= 0) {
        setStatus('Please enter a valid amount');
        setStatusType('error');
        return;
      }

      // Validate recipient address
      if (!isValidPublicKey(recipient)) {
        setStatus('Please enter a valid Solana address');
        setStatusType('error');
        return;
      }

      // Generate task keypair
      const taskKeypair = Keypair.generate();
      const recipientPubkey = new PublicKey(recipient);
      const program_id = new PublicKey(programId);

      // Derive PDAs
      const textEncoder = new TextEncoder();
      const [registryPda] = PublicKey.findProgramAddressSync(
        [textEncoder.encode('registry')],
        program_id
      );
      const [escrowPda] = PublicKey.findProgramAddressSync(
        [textEncoder.encode('escrow')],
        program_id
      );

      // Build trigger object
      let trigger: any;
      if (triggerType === 'slot') {
        const slot = parseInt(triggerSlot);
        if (slot <= currentSlot) {
          setStatus(`Trigger slot must be in the future. Current slot: ${currentSlot}`);
          setStatusType('error');
          return;
        }
        trigger = { slot: new BN(slot) };
      } else {
        // Validate monitored account
        if (!isValidPublicKey(monitoredAccount)) {
          setStatus('Please enter a valid monitored account address');
          setStatusType('error');
          return;
        }

        // Threshold in lamports (user enters lamports directly)
        const thresholdLamports = parseFloat(threshold);
        if (thresholdLamports <= 0) {
          setStatus('Please enter a valid threshold amount');
          setStatusType('error');
          return;
        }

        trigger = {
          accountState: {
            account: new PublicKey(monitoredAccount),
            conditionType: conditionType === 'above'
              ? { balanceAbove: {} }
              : { balanceBelow: {} },
            threshold: new BN(thresholdLamports)
          }
        };
      }

      // Serialize instruction data
      const triggerBytes = serializeTrigger(trigger);
      const taskTypeBytes = new Uint8Array([0]); // Transfer = 0
      const recipientBytes = recipientPubkey.toBytes();
      const amountBytes = serializeU64(new BN(amountLamports));
      const discriminatorBytes = new Uint8Array(CREATE_TASK_DISCRIMINATOR);

      const instructionData = concatTypedArrays(
        discriminatorBytes,
        triggerBytes,
        taskTypeBytes,
        recipientBytes,
        amountBytes
      );

      // Build accounts array
      const accounts = [
        { pubkey: registryPda, isSigner: false, isWritable: true },
        { pubkey: taskKeypair.publicKey, isSigner: true, isWritable: true },
        { pubkey: publicKey, isSigner: true, isWritable: true },
        { pubkey: escrowPda, isSigner: false, isWritable: true },
        { pubkey: SystemProgram.programId, isSigner: false, isWritable: false },
      ];

      // Fetch node accounts for load balancing
      try {
        const programAccounts = await connection.getProgramAccounts(program_id);
        const nodeAccounts = programAccounts
          .filter(({ account }) => account.data.length >= 8)
          .slice(0, 10)
          .map(({ pubkey }) => ({
            pubkey,
            isSigner: false,
            isWritable: true,
          }));

        accounts.push(...nodeAccounts);
        console.log(`Added ${nodeAccounts.length} node accounts for load balancing`);
      } catch (error) {
        console.warn('Could not fetch node accounts:', error);
      }

      // Add monitored account to remaining_accounts for AccountState trigger
      if (triggerType === 'accountState' && monitoredAccount) {
        accounts.push({
          pubkey: new PublicKey(monitoredAccount),
          isSigner: false,
          isWritable: false,
        });
        console.log('Added monitored account to remaining_accounts:', monitoredAccount);
      }

      // Build instruction
      const instruction = new TransactionInstruction({
        keys: accounts,
        programId: program_id,
        data: Buffer.from(instructionData),
      });

      // Create transaction
      const transaction = new Transaction().add(instruction);
      transaction.feePayer = publicKey;

      // Get recent blockhash
      const { blockhash, lastValidBlockHeight } = await connection.getLatestBlockhash('finalized');
      transaction.recentBlockhash = blockhash;

      // Sign with task keypair
      transaction.partialSign(taskKeypair);

      // Sign with wallet
      const signedTx = await signTransaction(transaction);

      // Send transaction
      let signature: string | undefined;
      try {
        signature = await connection.sendRawTransaction(
          signedTx.serialize(),
          {
            skipPreflight: false,
            preflightCommitment: 'confirmed',
            maxRetries: 3
          }
        );
      } catch (err: any) {
        // Handle duplicate submission silently in logs
        if (err.message && err.message.includes('already been processed')) {
          console.log('Transaction already processed (duplicate submission)');

          // Still show success to user without confusing message
          setStatus('Task created successfully!');
          setStatusType('success');
          clearForm();
          return;
        }
        throw err;
      }

      // Confirm transaction
      const confirmation = await connection.confirmTransaction(
        {
          signature,
          blockhash,
          lastValidBlockHeight
        },
        'confirmed'
      );

      if (confirmation.value.err) {
        throw new Error(`Transaction failed: ${JSON.stringify(confirmation.value.err)}`);
      }

      // Log full signature to console
      console.log('Task created successfully!');
      console.log('Transaction signature:', signature);
      console.log('View on explorer: https://explorer.solana.com/tx/' + signature + '?cluster=devnet');

      // Show FULL signature to user
      setStatus(`Task created successfully! Tx: ${signature}`);
      setStatusType('success');

      clearForm();
    } catch (error) {
      console.error('Create task error:', error);
      let errorMessage = 'Failed to create task';

      if (error instanceof Error) {
        // Handle duplicate submission in catch block
        if (error.message.includes('already been processed')) {
          console.log('Transaction already processed (duplicate submission)');
          setStatus('Task created successfully!');
          setStatusType('success');
          clearForm();
          return;
        }
        if (error.message.includes('insufficient funds')) {
          errorMessage = 'Insufficient funds in wallet';
        } else if (error.message.includes('Invalid public key')) {
          errorMessage = 'Invalid recipient address';
        } else if (error.message.includes('NoNodesAvailable')) {
          errorMessage = 'No nodes available. Please wait for nodes to register.';
        } else if (error.message.includes('0x1')) {
          errorMessage = 'Assertion failed - check monitored account balance or threshold';
        } else {
          errorMessage = `Failed to create task: ${error.message}`;
        }
      }

      setStatus(errorMessage);
      setStatusType('error');
    }
  };

  // Clear form helper
  const clearForm = () => {
    setTriggerSlot('');
    setMonitoredAccount('');
    setThreshold('');
    setRecipient('');
    setAmount('');
  };

  return (
    <div className="glass-card">
      <h3>⚡ Create Scheduled Task</h3>

      {/* Trigger Type Selection */}
      <div className="form-group">
        <label className="form-label">Trigger Type</label>
        <select
          className="form-select"
          value={triggerType}
          onChange={(e) => setTriggerType(e.target.value as 'slot' | 'accountState')}
        >
          <option value="slot">Slot-based Trigger</option>
          <option value="accountState">Account State Trigger</option>
        </select>
      </div>

      <div className="task-form">
        {/* Trigger Configuration */}
        {triggerType === 'slot' ? (
          <div className="form-group">
            <label className="form-label" htmlFor="triggerSlot">
              Trigger Slot (Current: {currentSlot.toLocaleString()})
            </label>
            <input
              type="number"
              id="triggerSlot"
              className="form-input"
              value={triggerSlot}
              onChange={(e) => setTriggerSlot(e.target.value)}
              placeholder="Future slot number"
              min={currentSlot + 1}
              autoComplete="off"
            />
          </div>
        ) : (
          <>
            <div className="form-group">
              <label className="form-label" htmlFor="monitoredAccount">Monitored Account</label>
              <input
                type="text"
                id="monitoredAccount"
                className="form-input"
                value={monitoredAccount}
                onChange={(e) => setMonitoredAccount(e.target.value)}
                placeholder="Account address to monitor"
                autoComplete="off"
              />
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="conditionType">Condition Type</label>
              <select
                id="conditionType"
                className="form-select"
                value={conditionType}
                onChange={(e) => setConditionType(e.target.value as 'above' | 'below')}
              >
                <option value="above">Balance Above</option>
                <option value="below">Balance Below</option>
              </select>
            </div>
            <div className="form-group">
              <label className="form-label" htmlFor="threshold">
                Threshold (lamports)
              </label>
              <input
                type="number"
                id="threshold"
                className="form-input"
                value={threshold}
                onChange={(e) => setThreshold(e.target.value)}
                placeholder="Threshold amount in lamports"
                step="1"
                min="0"
                autoComplete="off"
              />
              <small style={{ color: '#888', fontSize: '0.85rem', marginTop: '4px', display: 'block' }}>
                1 SOL = 1,000,000,000 lamports
              </small>
            </div>
          </>
        )}

        {/* Task Configuration */}
        <div className="form-group">
          <label className="form-label" htmlFor="recipient">Recipient Address</label>
          <input
            type="text"
            id="recipient"
            className="form-input"
            value={recipient}
            onChange={(e) => setRecipient(e.target.value)}
            placeholder="Solana address (pubkey)"
            autoComplete="off"
          />
        </div>
        <div className="form-group">
          <label className="form-label" htmlFor="amount">Amount (lamports)</label>
          <input
            type="number"
            id="amount"
            className="form-input"
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            placeholder="Amount in lamports"
            min="1"
            autoComplete="off"
          />
        </div>
      </div>

      <div style={{ textAlign: 'center' }}>
        <button
          onClick={createTask}
          className="btn btn-primary"
          disabled={!isFormValid()}
        >
          <span className="rocket-icon">✨</span>
          Create Task
          {statusType === 'loading' && <span className="spinner"></span>}
        </button>
      </div>

      {status && (
        <div className={`status-message status-${statusType}`}>
          {status}
        </div>
      )}

      {/* CSS to prevent autofill white background */}
      <style>{`
        input:-webkit-autofill,
        input:-webkit-autofill:hover,
        input:-webkit-autofill:focus,
        input:-webkit-autofill:active {
          -webkit-box-shadow: 0 0 0 30px var(--input-bg, #1a1a2e) inset !important;
          -webkit-text-fill-color: var(--input-text, #ffffff) !important;
          transition: background-color 5000s ease-in-out 0s;
        }

        input[type="number"]::-webkit-inner-spin-button,
        input[type="number"]::-webkit-outer-spin-button {
          opacity: 1;
        }
      `}</style>
    </div>
  );
};

export default TaskCreator;

