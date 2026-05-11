import React, { useState, useMemo } from 'react';
import { ConnectionProvider, WalletProvider } from '@solana/wallet-adapter-react';
import { WalletAdapterNetwork } from '@solana/wallet-adapter-base';
import { PhantomWalletAdapter } from '@solana/wallet-adapter-phantom';
import { WalletModalProvider } from '@solana/wallet-adapter-react-ui';
import { Connection, clusterApiUrl } from '@solana/web3.js';

import CosmicBackground from './components/CosmicBackground';
import NetworkConfig from './components/NetworkConfig';
import SlotTracker from './components/SlotTracker';
import WalletConnection from './components/WalletConnection';
import TaskCreator from './components/TaskCreator';

import './App.css';
import '@solana/wallet-adapter-react-ui/styles.css';

function App() {
  const [connection, setConnection] = useState<Connection | null>(
    new Connection(clusterApiUrl(WalletAdapterNetwork.Devnet), 'confirmed')
  );
  const [rpcUrl, setRpcUrl] = useState('https://api.devnet.solana.com');
  const [programId, setProgramId] = useState('q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr');

  // Configure wallet adapters
  const wallets = useMemo(
    () => [
      new PhantomWalletAdapter(),
    ],
    []
  );

  const handleNetworkChange = (newConnection: Connection, newRpcUrl: string) => {
    setConnection(newConnection);
    setRpcUrl(newRpcUrl);
  };

  const handleProgramIdChange = (newProgramId: string) => {
    setProgramId(newProgramId);
  };

  return (
    <ConnectionProvider endpoint={rpcUrl}>
      <WalletProvider wallets={wallets} autoConnect>
        <WalletModalProvider>
          <div className="App">
            <CosmicBackground />

            <div className="container">
              {/* Header */}
              <div className="header">
                <h1>
                  <span className="rocket-icon">🚀</span>
                  Aura Network
                  <span className="rocket-icon">🚀</span>
                </h1>
                <p>Decentralized automation layer on Solana</p>
              </div>

              {/* Slot Tracker */}
              <SlotTracker connection={connection} />

              {/* Network Configuration */}
              <NetworkConfig
                onNetworkChange={handleNetworkChange}
                onProgramIdChange={handleProgramIdChange}
              />

              {/* Wallet Connection */}
              <WalletConnection />

              {/* Task Creator */}
              <TaskCreator connection={connection} programId={programId} />
            </div>
          </div>
        </WalletModalProvider>
      </WalletProvider>
    </ConnectionProvider>
  );
}

export default App;
