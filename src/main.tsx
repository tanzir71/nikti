import { PRODUCT_NAME } from '@/brand';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './app';
import { ReadinessProvider } from './features/readiness/readiness-provider';
import './styles.css';

const root = document.getElementById('root');
if (!root) throw new Error(`${PRODUCT_NAME} root element is missing`);

createRoot(root).render(
  <StrictMode>
    <ReadinessProvider><App /></ReadinessProvider>
  </StrictMode>,
);
