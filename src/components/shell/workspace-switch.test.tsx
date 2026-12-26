import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

import { SETUP_VERSION, useUiStore } from '@/store/ui-store';
import { AppShell } from './app-shell';

const mocks = vi.hoisted(() => ({
  desktop: vi.fn(),
  listThreads: vi.fn(),
  getWorkspaceState: vi.fn(),
  switchWorkspace: vi.fn(),
}));

vi.mock('@/lib/pdf', () => ({
  extractPdfText: vi.fn(),
  renderPdfPage: vi.fn(),
  evidenceOverlayStyle: vi.fn(),
}));

vi.mock('@/lib/ipc', async importOriginal => {
  const original = await importOriginal<typeof import('@/lib/ipc')>();
  const unlisten = async () => () => undefined;
  return {
    ...original,
    isDesktopRuntime: () => true,
    desktop: mocks.desktop,
    getInferenceConfiguration: async () => ({ managed: false }),
    listThreads: mocks.listThreads,
    switchWorkspace: mocks.switchWorkspace,
    getWorkspaceState: mocks.getWorkspaceState,
    getHealth: async () => 'ready',
    getReindexStatus: async () => ({ state: 'idle', message: 'Ready' }),
    getInferenceStatus: async () => ({
      state: 'disabled',
      egressActive: false,
      message: 'Disabled',
    }),
    onReindexStatusChanged: unlisten,
    onInferenceStatusChanged: unlisten,
    onConversationToken: unlisten,
    onConversationProgress: unlisten,
    onConversationFetch: unlisten,
    onStartModelUpdated: unlisten,
    getStartModel: async () => null,
    getIdeaSettings: async () => ({ refreshOnLaunch: false }),
  };
});

beforeEach(() => {
  useUiStore.setState({
    selectedThreadId: null,
    onboardingVersion: 1,
    quickChecksEnabled: false,
  });
  let started = false;
  mocks.desktop.mockReset().mockImplementation(async (command: string) => {
    if (command === 'setup_started') return started;
    if (command === 'device_network') return { started };
    if (command === 'workspace_info') return { path: 'Test workspace' };
    if (command === 'configure_network') started = true;
    if (command === 'desk_changes_since') {
      return {
        changes: [],
        companies: [],
        schedule: [],
        workflows: 0,
        claims: 0,
        publicRequests: 0,
      };
    }
    return null;
  });
  mocks.listThreads
    .mockReset()
    .mockResolvedValueOnce([])
    .mockRejectedValueOnce('Thread list unavailable');
  mocks.getWorkspaceState.mockResolvedValue({
    id: 'sample',
    sampleAvailable: true,
  });
  mocks.switchWorkspace
    .mockReset()
    .mockResolvedValue({ id: 'primary', sampleAvailable: true });
});

it('opens a fresh local workspace with a usable composer and no login step', async () => {
  useUiStore.setState({ onboardingVersion: 0 });
  mocks.getWorkspaceState.mockResolvedValue({
    id: 'primary',
    sampleAvailable: true,
  });
  render(<AppShell />);

  await screen.findByRole('dialog', {
    name: 'Three choices, then you are in. No account.',
  });
  await screen.findByText('Test workspace');
  expect(mocks.listThreads).not.toHaveBeenCalled();
  expect(document.querySelector('.app-shell')).toBeNull();
  expect(
    screen.queryByText(/sign(?:ing)? in|log in|create an account/i),
  ).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('switch', { name: 'Stay fully offline' }));
  fireEvent.click(screen.getByRole('button', { name: 'Start' }));
  await waitFor(() =>
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument(),
  );
  expect(mocks.desktop).not.toHaveBeenCalledWith(
    'setup_model',
    expect.anything(),
  );

  const composer = await screen.findByRole('textbox', {
    name: 'Start a new thread',
  });
  expect(composer).toBeEnabled();
  expect(useUiStore.getState().onboardingVersion).toBe(SETUP_VERSION);
  expect(
    screen.queryByRole('button', { name: /sign in|log in/i }),
  ).not.toBeInTheDocument();
});

it('returns from sample mode even when loading primary threads fails', async () => {
  mocks.desktop.mockImplementation(async (command: string) => {
    if (command === 'setup_started') return true;
    if (command === 'device_network') return { started: true };
    return null;
  });
  render(<AppShell />);
  const returnButton = await screen.findByRole('button', {
    name: 'Return to my workspace',
  });
  expect(
    screen.queryByRole('button', { name: /sign in/i }),
  ).not.toBeInTheDocument();
  fireEvent.click(returnButton);

  await waitFor(() =>
    expect(mocks.switchWorkspace).toHaveBeenCalledWith('primary'),
  );
  await waitFor(() =>
    expect(screen.queryByText('Sample workspace')).not.toBeInTheDocument(),
  );
  expect(
    await screen.findByText('Thread list unavailable'),
  ).toBeInTheDocument();
  expect(screen.getByTitle('Local index ready')).toHaveTextContent(
    'Stays on this device',
  );
});

it('leaves first-run choices pending after a visit to the sample workspace', async () => {
  useUiStore.setState({ onboardingVersion: 0 });
  mocks.getWorkspaceState.mockResolvedValue({
    id: 'primary',
    sampleAvailable: true,
  });
  mocks.switchWorkspace.mockResolvedValueOnce({
    id: 'sample',
    sampleAvailable: true,
  });
  render(<AppShell />);
  fireEvent.click(
    await screen.findByRole('button', { name: 'Open the sample workspace' }),
  );
  fireEvent.click(
    await screen.findByRole('button', { name: 'Return to my workspace' }),
  );
  await screen.findByText('Test workspace');
  expect(useUiStore.getState().onboardingVersion).toBe(0);
  expect(mocks.listThreads).toHaveBeenCalledTimes(1);
  expect(mocks.desktop.mock.calls.map(([command]) => command)).not.toContain(
    'configure_network',
  );
  expect(
    screen.queryByRole('button', { name: 'Cancel' }),
  ).not.toBeInTheDocument();
});

it('waits for the primary workspace even if another folder completed setup', async () => {
  useUiStore.setState({ onboardingVersion: SETUP_VERSION });
  let resolve!: (workspace: { id: string; sampleAvailable: boolean }) => void;
  mocks.getWorkspaceState.mockReturnValueOnce(
    new Promise(done => {
      resolve = done;
    }),
  );
  render(<AppShell />);
  expect(screen.getByRole('status')).toHaveTextContent('Opening workspace');
  expect(document.querySelector('.app-shell')).toBeNull();
  resolve({ id: 'primary', sampleAvailable: true });
  await screen.findByText('Test workspace');
  expect(
    screen.queryByRole('button', { name: 'Cancel' }),
  ).not.toBeInTheDocument();
  expect(mocks.listThreads).not.toHaveBeenCalled();
});
