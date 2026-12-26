import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import type { ImportedDataset, ParsedTerminalCommand, ThreadSummary } from '@contracts/index';
import { importAnalystCsv, parseTerminalCommand } from '@/lib/ipc';
import { DatasetImport } from './dataset-import';

vi.mock('@/lib/ipc', async (original) => ({
  ...await original<typeof import('@/lib/ipc')>(),
  importAnalystCsv: vi.fn(),
  parseTerminalCommand: vi.fn(),
}));

const thread: ThreadSummary = {
  id: 'thread-a',
  title: 'Close review',
  kind: 'terminal',
  pinned: false,
  scope: 'CORE',
  period: null,
  updated_at: '2026-09-30T00:00:00Z',
};
const imported: ImportedDataset = {
  id: '00000000-0000-4000-8000-000000000001',
  documentId: 'analyst-csv:00000000-0000-4000-8000-000000000001',
  fileName: 'ratios.csv',
  contentHash: 'sha256:test',
  rows: 2,
  columns: 2,
  command: 'CORE DATASET 00000000-0000-4000-8000-000000000001',
};
const parsed = {
  canonicalText: imported.command,
} as ParsedTerminalCommand;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it('imports bounded bytes and executes the native canonical dataset command', async () => {
  vi.mocked(importAnalystCsv).mockResolvedValue(imported);
  vi.mocked(parseTerminalCommand).mockResolvedValue(parsed);
  const onEntry = vi.fn(async () => {});
  render(<DatasetImport thread={thread} onEntry={onEntry} />);
  const bytes = Uint8Array.from([97, 10, 49, 10]);
  const file = new File([bytes], 'ratios.csv', { type: 'text/csv' });
  Object.defineProperty(file, 'arrayBuffer', { value: async () => bytes.buffer });
  fireEvent.change(screen.getByLabelText('Import analyst CSV'), {
    target: { files: [file] },
  });

  await waitFor(() => expect(importAnalystCsv).toHaveBeenCalledWith(
    thread.id,
    'ratios.csv',
    [97, 10, 49, 10],
  ));
  expect(parseTerminalCommand).toHaveBeenCalledWith(imported.command);
  await waitFor(() => expect(onEntry).toHaveBeenCalledWith(
    imported.command,
    { command: imported.command, translated: false, mode: 'command' },
    expect.any(Number),
  ));
  expect(screen.getByRole('status').textContent).toContain('2 records · 2 columns');
});

it('rejects oversized files before reading or invoking native code', () => {
  const onEntry = vi.fn(async () => {});
  render(<DatasetImport thread={thread} onEntry={onEntry} />);
  const file = new File([new Uint8Array(128 * 1024 + 1)], 'too-large.csv');
  const read = vi.fn();
  Object.defineProperty(file, 'arrayBuffer', { value: read });
  fireEvent.change(screen.getByLabelText('Import analyst CSV'), {
    target: { files: [file] },
  });
  expect(screen.getByRole('alert').textContent).toContain('128 KiB');
  expect(read).not.toHaveBeenCalled();
  expect(importAnalystCsv).not.toHaveBeenCalled();
  expect(onEntry).not.toHaveBeenCalled();
});

it('does not execute a completed import after the visible thread changes', async () => {
  let finish: ((value: ImportedDataset) => void) | undefined;
  vi.mocked(importAnalystCsv).mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  const onEntry = vi.fn(async () => {});
  const view = render(<DatasetImport thread={thread} onEntry={onEntry} />);
  const bytes = Uint8Array.from([97, 10, 49, 10]);
  const file = new File([bytes], 'ratios.csv');
  Object.defineProperty(file, 'arrayBuffer', { value: async () => bytes.buffer });
  fireEvent.change(screen.getByLabelText('Import analyst CSV'), {
    target: { files: [file] },
  });
  await waitFor(() => expect(importAnalystCsv).toHaveBeenCalled());
  view.rerender(<DatasetImport thread={{ ...thread, id: 'thread-b' }} onEntry={onEntry} />);
  finish?.(imported);
  await waitFor(() => expect(screen.getByText('Import analyst CSV')).toBeTruthy());
  expect(parseTerminalCommand).not.toHaveBeenCalled();
  expect(onEntry).not.toHaveBeenCalled();
});
