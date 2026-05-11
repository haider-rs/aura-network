import React, { useState } from 'react';
import { Connection } from '@solana/web3.js';

interface NetworkConfigProps {
  onNetworkChange: (connection: Connection, rpcUrl: string) => void;
  onProgramIdChange: (programId: string) => void;
}

const NetworkConfig: React.FC<NetworkConfigProps> = ({ onNetworkChange, onProgramIdChange }) => {
  const [isCollapsed, setIsCollapsed] = useState(true);
  const [rpcUrl, setRpcUrl] = useState('https://api.devnet.solana.com');
  const [programId, setProgramId] = useState('q9sCWz6hQMCvVbVmEtt9zh8WtYQDn8xWGEkQ4h6AzHr');
  const [status, setStatus] = useState('');
  const [statusType, setStatusType] = useState<'success' | 'error' | 'loading'>('success');

  const handleSetNetwork = async () => {
    try {
      setStatus('Connecting to network...');
      setStatusType('loading');

      if (!rpcUrl.trim()) {
        setStatus('Please enter RPC URL');
        setStatusType('error');
        return;
      }

      // Test connection
      const testConnection = new Connection(rpcUrl, 'confirmed');
      await testConnection.getSlot();

      // Update parent components
      onNetworkChange(testConnection, rpcUrl);
      onProgramIdChange(programId);

      const networkName = rpcUrl.includes('devnet') ? 'devnet' :
        rpcUrl.includes('mainnet') ? 'mainnet' : 'custom';
      setStatus(`Connected to ${networkName}`);
      setStatusType('success');

    } catch (error) {
      console.error('Network connection error:', error);
      setStatus(`Failed to connect: ${error instanceof Error ? error.message : 'Unknown error'}`);
      setStatusType('error');
    }
  };

  const toggleCollapse = () => {
    setIsCollapsed(!isCollapsed);
  };

  return (
    <div className="demo-config-section">
      <div className="demo-config-header" onClick={toggleCollapse}>
        <span className="demo-config-icon">⚙️</span>
        <span>Network Configuration</span>
        <span className={`demo-config-toggle ${isCollapsed ? 'collapsed' : ''}`}>▼</span>
      </div>
      <div className={`demo-config-content ${isCollapsed ? 'collapsed' : ''}`}>
        <div className="demo-config-grid">
          <div className="demo-config-item">
            <label className="demo-label" htmlFor="rpcUrl">RPC Network URL</label>
            <input
              type="text"
              id="rpcUrl"
              className="demo-input"
              value={rpcUrl}
              onChange={(e) => setRpcUrl(e.target.value)}
              placeholder="Enter RPC URL"
            />
          </div>
          <div className="demo-config-item">
            <label className="demo-label" htmlFor="programAddress">Program Address</label>
            <input
              type="text"
              id="programAddress"
              className="demo-input"
              value={programId}
              onChange={(e) => setProgramId(e.target.value)}
              placeholder="Enter program address"
            />
          </div>
        </div>
        <div className="demo-config-actions">
          <button onClick={handleSetNetwork} className="btn btn-secondary btn-sm">
            <span>🔗</span>
            Set Network
          </button>
          <div className="network-status">
            {status && (
              <div className={`status-message status-${statusType}`} style={{ margin: 0, padding: '0.5rem', fontSize: '0.8rem' }}>
                {status}
                {statusType === 'loading' && <span className="spinner"></span>}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

export default NetworkConfig;
