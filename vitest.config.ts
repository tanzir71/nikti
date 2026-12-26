import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';
import { fileURLToPath, URL } from 'node:url';

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
      '@contracts': fileURLToPath(
        new URL('./packages/contracts/src', import.meta.url),
      ),
    },
  },
  test: {
    environment: 'jsdom',
    // Concurrent jsdom workers can page heavily on Windows during native builds.
    ...(process.platform === 'win32' && { maxWorkers: 2, testTimeout: 30_000 }),
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    exclude: ['src-tauri/**', 'node_modules/**'],
    clearMocks: true,
  },
});
