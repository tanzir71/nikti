import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

import { useUiStore } from '@/store/ui-store';
import { AppShell } from './app-shell';

const mocks = vi.hoisted(() => ({
  listThreads: vi.fn(),
  getWorkspaceState: vi.fn(),
  switchWorkspace: vi.fn(),
}));

vi.mock('@/lib/pdf', () => ({
  extractPdfText: vi.fn(),
  renderPdfPage: vi.fn(),
  evidenceOverlayStyle: vi.fn(),
}));

vi.mock('@/lib/ipc', async (importOriginal) => {
  const original = await importOriginal<typeof import('@/lib/ipc')>();
  const unlisten = async () => () => undefined;
  return {
    ...original,
    isDesktopRuntime: () => true,
    listThreads: mocks.listThreads,
    switchWorkspace: mocks.switchWorkspace,
    getWorkspaceState: mocks.getWorkspaceState,
    getHealth: async () => 'ready',
    getReindexStatus: async () => ({ state: 'idle', message: 'Ready' }),
    getInferenceStatus: async () => ({ state: 'disabled', egressActive: false, message: 'Disabled' }),
    onReindexStatusChanged: unlisten,
    onInferenceStatusChanged: unlisten,
    onConversationToken: unlisten,
    onConversationProgress: unlisten,
    onStartModelUpdated: unlisten,
    getStartModel: async () => null,
    getIdeaSettings: async () => ({ refreshOnLaunch: false }),
  };
});

beforeEach(() => {
  useUiStore.setState({ selectedThreadId: null, onboardingVersion: 1, quickChecksEnabled: false });
  mocks.listThreads.mockReset().mockResolvedValueOnce([]).mockRejectedValueOnce('Thread list unavailable');
  mocks.getWorkspaceState.mockResolvedValue({ id: 'sample', sampleAvailable: true });
  mocks.switchWorkspace.mockReset().mockResolvedValue({ id: 'primary', sampleAvailable: true });
});

it('opens a fresh local workspace with a usable composer and no login step', async () => {
  useUiStore.setState({ onboardingVersion: 0 });
  mocks.getWorkspaceState.mockResolvedValue({ id: 'primary', sampleAvailable: true });
  render(<AppShell />);

  await screen.findByRole('dialog', { name: 'Ready in under a minute' });
  expect(screen.queryByText(/sign(?:ing)? in|log in|create an account/i)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Skip onboarding' }));

  const composer = await screen.findByRole('textbox', { name: 'Start a new thread' });
  expect(composer).toBeEnabled();
  expect(screen.queryByRole('button', { name: /sign in|log in/i })).not.toBeInTheDocument();
});

it('returns from sample mode even when loading primary threads fails', async () => {
  render(<AppShell />);
  const returnButton = await screen.findByRole('button', { name: 'Return to my workspace' });
  expect(screen.queryByRole('button', { name: /sign in/i })).not.toBeInTheDocument();
  fireEvent.click(returnButton);

  await waitFor(() => expect(mocks.switchWorkspace).toHaveBeenCalledWith('primary'));
  await waitFor(() => expect(screen.queryByText('Sample workspace')).not.toBeInTheDocument());
  expect(screen.getByText('Thread list unavailable')).toBeInTheDocument();
});
