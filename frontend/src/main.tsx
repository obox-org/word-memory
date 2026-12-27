import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from './App';
import { PetStage } from './pet/PetStage';
import './styles.css';

const isPetMode =
  typeof window !== 'undefined' &&
  (document.documentElement.classList.contains('wm-pet-mode') ||
    window.location.hash === '#pet' ||
    /(?:^|\/)pet\.html$/i.test(window.location.pathname));

if (isPetMode && typeof document !== 'undefined') {
  document.documentElement.classList.add('obox-transparent', 'wm-pet-mode');
  document.documentElement.style.background = 'transparent';
  document.documentElement.style.backgroundColor = 'rgba(0, 0, 0, 0)';
  document.documentElement.style.colorScheme = 'normal';
  document.body.style.background = 'transparent';
  document.body.style.backgroundColor = 'rgba(0, 0, 0, 0)';
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>{isPetMode ? <PetStage /> : <App />}</React.StrictMode>,
);
