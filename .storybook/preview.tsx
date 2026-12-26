import type { Preview } from '@storybook/react-vite';
import '../src/styles.css';
import { installTauriMock } from './tauri-mock';

installTauriMock({});

const preview: Preview = {
  parameters: { layout: 'padded', a11y: { test: 'error' }, backgrounds: { default: 'workbench', values: [{ name: 'workbench', value: '#121517' }] } },
  decorators: [(Story) => <div className="app-shell" style={{ minHeight: '100vh', padding: 24 }}><Story /></div>],
};
export default preview;
