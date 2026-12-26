import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { OnboardingDialog } from './onboarding-dialog';

const { desktop } = vi.hoisted(() => ({ desktop: vi.fn() }));
vi.mock('@/lib/ipc', () => ({
  desktop,
  getInferenceConfiguration: async () => ({ managed: false }),
}));

beforeEach(() => {
  desktop.mockImplementation(async (command: string) => {
    if (command === 'workspace_info') return { path: 'Test workspace' };
    if (command === 'device_network') return { started: false };
    if (command === 'setup_model') return { servers: [], status: null };
    return null;
  });
});
afterEach(() => {
  cleanup();
  desktop.mockReset();
});

it('keeps setup open when no local model is available', async () => {
  const done = vi.fn();
  render(<OnboardingDialog onDone={done} />);
  await screen.findByText('Test workspace');
  expect(desktop.mock.calls.map(([command]) => command)).toEqual([
    'workspace_info',
    'device_network',
  ]);
  fireEvent.click(screen.getByRole('switch', { name: 'Company filings' }));
  fireEvent.click(screen.getByRole('button', { name: 'Start' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('No model found');
  expect(desktop).not.toHaveBeenCalledWith(
    'configure_network',
    expect.anything(),
  );
  expect(done).not.toHaveBeenCalled();
});

it('lets an offline user start without a model or SEC contact', async () => {
  const done = vi.fn();
  render(<OnboardingDialog onDone={done} />);
  await screen.findByText('Test workspace');
  fireEvent.click(screen.getByRole('switch', { name: 'Stay fully offline' }));
  fireEvent.click(screen.getByRole('button', { name: 'Start' }));
  await waitFor(() => expect(done).toHaveBeenCalledWith(false));
  expect(desktop).not.toHaveBeenCalledWith('setup_model', expect.anything());
  expect(desktop).toHaveBeenCalledWith('configure_network', {
    choices: expect.objectContaining({ offline: true }),
  });
});

it('waits for an explicit model choice when the server lists several', async () => {
  const done = vi.fn();
  desktop.mockImplementation(
    async (command: string, args?: { input?: { model?: string } }) => {
      if (command === 'workspace_info') return { path: 'Test workspace' };
      if (command === 'device_network') return { started: false };
      if (command !== 'setup_model') return null;
      const selected = args?.input?.model;
      return {
        servers: [
          {
            provider: 'LM Studio',
            base: 'http://127.0.0.1:1234/v1',
            found: true,
            models: [
              { id: 'large', context: 16384 },
              { id: 'small', context: 4096 },
            ],
          },
        ],
        chooseModel: !selected,
        status: selected
          ? {
              state: 'ready',
              model: selected,
              providerLabel: 'LM Studio',
              contextLength: 4096,
            }
          : null,
      };
    },
  );
  render(<OnboardingDialog onDone={done} />);
  await screen.findByText('Test workspace');
  fireEvent.click(screen.getByRole('switch', { name: 'Company filings' }));
  fireEvent.click(screen.getByRole('button', { name: 'Start' }));
  const choice = await screen.findByRole('combobox', {
    name: 'Installed model',
  });
  expect(choice).toHaveValue('');
  expect(screen.getByRole('button', { name: 'Start' })).toBeDisabled();
  fireEvent.change(choice, { target: { value: 'small' } });
  fireEvent.click(screen.getByRole('button', { name: 'Start' }));
  const next = await screen.findByRole('button', { name: 'Continue' });
  expect(done).not.toHaveBeenCalled();
  fireEvent.click(next);
  await waitFor(() => expect(done).toHaveBeenCalledWith(false));
  expect(desktop).toHaveBeenCalledWith(
    'setup_model',
    expect.objectContaining({
      input: expect.objectContaining({ model: 'small' }),
      acceptedContextLength: 4096,
    }),
  );
});

it('does not repeat network probes when reopening setup', async () => {
  desktop.mockImplementation(async (command: string) => {
    if (command === 'workspace_info') return { path: 'Test workspace' };
    if (command === 'device_network')
      return { started: true, sources: [], saudi: false, offline: false };
    return null;
  });
  render(<OnboardingDialog onDone={vi.fn()} />);
  await screen.findByText('Test workspace');
  expect(desktop).not.toHaveBeenCalledWith('setup_model', expect.anything());
  expect(desktop).not.toHaveBeenCalledWith(
    'discover_models',
    expect.anything(),
  );
});

it('lets a user retry a local settings failure or return to Settings', async () => {
  const close = vi.fn();
  desktop.mockRejectedValueOnce(new Error('Workspace folder unavailable'));
  render(<OnboardingDialog onDone={vi.fn()} onClose={close} />);
  expect(await screen.findByRole('alert')).toHaveTextContent(
    'Workspace folder unavailable',
  );
  expect(screen.getByRole('button', { name: 'Start' })).toBeDisabled();
  fireEvent.click(
    screen.getByRole('button', { name: 'Retry loading settings' }),
  );
  await screen.findByText('Test workspace');
  expect(screen.getByRole('button', { name: 'Start' })).toBeEnabled();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(close).toHaveBeenCalledTimes(1);
  expect(desktop.mock.calls.map(([command]) => command)).not.toContain(
    'setup_model',
  );
});
