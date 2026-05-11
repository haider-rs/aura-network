import React, { useState, useEffect } from 'react';
import { Connection } from '@solana/web3.js';

interface SlotTrackerProps {
  connection: Connection | null;
}

const SlotTracker: React.FC<SlotTrackerProps> = ({ connection }) => {
  const [currentSlot, setCurrentSlot] = useState(0);
  const [isTracking, setIsTracking] = useState(false);
  const [status, setStatus] = useState('Not connected');

  useEffect(() => {
    let slotInterval: NodeJS.Timeout | null = null;
    let syncInterval: NodeJS.Timeout | null = null;

    if (connection) {
      setIsTracking(true);
      setStatus('Live updates active');

      // Initial slot fetch
      const fetchInitialSlot = async () => {
        try {
          const slot = await connection.getSlot();
          setCurrentSlot(slot);
        } catch (error) {
          console.error('Failed to fetch initial slot:', error);
        }
      };

      fetchInitialSlot();

      // Increment slot every 400ms (approximate Solana slot time)
      slotInterval = setInterval(() => {
        setCurrentSlot(prev => prev + 1);
      }, 400);

      // Re-sync with network every 30 seconds
      syncInterval = setInterval(async () => {
        try {
          const networkSlot = await connection.getSlot();
          setCurrentSlot(networkSlot);
          console.log('Slot synced with network:', networkSlot);
        } catch (error) {
          console.error('Failed to sync slot:', error);
        }
      }, 30000);
    } else {
      setIsTracking(false);
      setStatus('Not connected');
    }

    return () => {
      if (slotInterval) clearInterval(slotInterval);
      if (syncInterval) clearInterval(syncInterval);
    };
  }, [connection]);

  return (
    <div className="glass-card slot-display">
      <h2>📊 Live Blockchain Status</h2>
      <div className="slot-container">
        <div className="slot-number">{currentSlot.toLocaleString()}</div>
        <div className="slot-label">Current Slot</div>
        <div className={`slot-status ${isTracking ? 'connected updating' : ''}`}>
          {status}
        </div>
      </div>
    </div>
  );
};

export default SlotTracker;