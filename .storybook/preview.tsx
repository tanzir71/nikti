import type { Preview } from '@storybook/react-vite';
import '../src/styles.css';
import { installTauriMock } from './tauri-mock';

installTauriMock({});

const preview: Preview = {
  globalTypes: {
    theme: {
      description: 'Application theme',
      toolbar: {
        icon: 'paintbrush',
        items: ['light', 'dark'],
        dynamicTitle: true,
      },
    },
  },
  initialGlobals: { theme: 'light' },
  parameters: {
    layout: 'fullscreen',
    a11y: { test: 'error' },
    backgrounds: { disable: true },
  },
  decorators: [
    (Story, context) => {
      document.documentElement.dataset.theme = context.globals.theme;
      return (
        <div
          style={{
            height: '100vh',
            overflow: 'auto',
            padding: context.parameters.appFrame ? 0 : 24,
            background: 'var(--bg-surface)',
          }}
        >
          <Story />
        </div>
      );
    },
  ],
};
export default preview;
