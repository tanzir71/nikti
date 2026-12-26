import './app/initial-theme';
import { PRODUCT_NAME } from '@/brand';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { getCurrentWindow } from '@tauri-apps/api/window';
import { isDesktopRuntime } from './lib/ipc';
import { FloatingPilot } from './modules/pilot/floating';
import { App } from './app';
import { ReadinessProvider } from './features/readiness/readiness-provider';
import './styles.css';

const root = document.getElementById('root');
if (!root) throw new Error(`${PRODUCT_NAME} root element is missing`);

const pilot = isDesktopRuntime() && getCurrentWindow().label === 'pilot';
createRoot(root).render(
  <StrictMode>
    {pilot ? (
      <FloatingPilot />
    ) : (
      <ReadinessProvider>
        <App />
      </ReadinessProvider>
    )}
  </StrictMode>,
);
