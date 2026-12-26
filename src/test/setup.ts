import '@testing-library/jest-dom/vitest';
import { cleanup, configure } from '@testing-library/react';
import { afterEach } from 'vitest';

if (process.platform === 'win32') configure({ asyncUtilTimeout: 8_000 });

afterEach(() => cleanup());
