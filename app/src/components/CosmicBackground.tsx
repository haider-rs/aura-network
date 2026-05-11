import React, { useEffect } from 'react';

const CosmicBackground: React.FC = () => {
  useEffect(() => {
    const starsContainer = document.getElementById('stars');
    const particlesContainer = document.getElementById('particles');
    
    if (starsContainer) {
      // Create stars
      for (let i = 0; i < 100; i++) {
        const star = document.createElement('div');
        star.className = 'star';
        star.style.left = Math.random() * 100 + '%';
        star.style.top = Math.random() * 100 + '%';
        star.style.width = Math.random() * 3 + 1 + 'px';
        star.style.height = star.style.width;
        star.style.animationDelay = Math.random() * 2 + 's';
        starsContainer.appendChild(star);
      }
    }
    
    if (particlesContainer) {
      // Create floating particles
      for (let i = 0; i < 20; i++) {
        const particle = document.createElement('div');
        particle.className = 'particle';
        particle.style.left = Math.random() * 100 + '%';
        particle.style.top = Math.random() * 100 + '%';
        particle.style.width = Math.random() * 8 + 4 + 'px';
        particle.style.height = particle.style.width;
        particle.style.animationDelay = Math.random() * 6 + 's';
        particle.style.animationDuration = (Math.random() * 4 + 4) + 's';
        particlesContainer.appendChild(particle);
      }
    }
  }, []);

  return (
    <div className="cosmic-background">
      <div className="stars" id="stars"></div>
      <div className="floating-particles" id="particles"></div>
    </div>
  );
};

export default CosmicBackground;