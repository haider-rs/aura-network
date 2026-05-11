import React from 'react';
import { useWallet } from '@solana/wallet-adapter-react';
import { WalletMultiButton } from '@solana/wallet-adapter-react-ui';

const WalletConnection: React.FC = () => {
  const { publicKey, connected } = useWallet();

  return (
    <div className="glass-card wallet-section">
      <h3>👛 Phantom Wallet Connection</h3>
      <WalletMultiButton />
      {connected && publicKey && (
        <div className="status-message status-success" style={{ marginTop: '1rem' }}>
          <div className="wallet-address">
            Connected: {publicKey.toString()}
          </div>
        </div>
      )}
    </div>
  );
};

export default WalletConnection;