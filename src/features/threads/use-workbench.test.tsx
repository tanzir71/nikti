import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { Finding, PersistedRun, PinnedViewRefresh, TerminalBlock, ThreadSummary } from '@contracts/index';
import { executeTerminalCommand, getLatestRun, listFindings, listThreads, refreshPinnedThread } from '@/lib/ipc';
import { useUiStore } from '@/store/ui-store';
import { useWorkbench } from './use-workbench';

vi.mock('@/lib/ipc', async (original) => ({
  ...await original<typeof import('@/lib/ipc')>(),
  isDesktopRuntime: () => true,
  listThreads: vi.fn(async () => []), getLatestRun: vi.fn(async () => null),
  listFindings: vi.fn(async () => []), listTerminalBlocks: vi.fn(async () => []),
  listPromotedViews: vi.fn(async () => []), listModelEdgeReviews: vi.fn(async () => []),
  getHealth: vi.fn(async () => 'ready'),
  getReindexStatus: vi.fn(async () => ({ state: 'idle', message: 'Ready' })),
  getInferenceStatus: vi.fn(async () => ({ state: 'disabled', egressActive: false, unavailableFeatures: [] })),
  onInferenceStatusChanged: vi.fn(async () => () => {}),
  onReindexStatusChanged: vi.fn(async () => () => {}),
  executeTerminalCommand: vi.fn(),
  refreshPinnedThread: vi.fn(async () => null),
}));
vi.mock('@/features/shared/utils', async (original) => ({
  ...await original<typeof import('@/features/shared/utils')>(),
  afterNextPaint: vi.fn(async () => {}),
}));

const thread: ThreadSummary = { id: 'thread', title: 'Close review', kind: 'terminal', pinned: false, scope: 'core', period: null, updated_at: '2026-09-09T00:00:00Z' };
beforeEach(() => {
  vi.mocked(listThreads).mockResolvedValue([thread]);
  vi.mocked(getLatestRun).mockResolvedValue(null);
  vi.mocked(listFindings).mockResolvedValue([]);
  useUiStore.setState({ selectedThreadId: thread.id });
});

it('shows the refreshed CHECK run when reopening a pinned thread', async () => {
  vi.mocked(listThreads).mockResolvedValue([{ ...thread, pinned: true }]);
  const run = { id: 'refreshed-run', threadId: thread.id, steps: [] } as unknown as PersistedRun;
  const refresh = { block: { canonical: { canonical: { command: 'check' } }, output: { columns: ['workflow_run_id'] } } } as unknown as PinnedViewRefresh;
  vi.mocked(refreshPinnedThread).mockImplementationOnce(async () => {
    vi.mocked(getLatestRun).mockResolvedValue(run);
    return refresh;
  });
  const { result } = renderHook(() => useWorkbench());
  await waitFor(() => expect(result.current.runs[thread.id]?.id).toBe(run.id));
  expect(result.current.pinnedRefreshes[thread.id]).toEqual(refresh);
  expect(result.current.selectedThreadId).toBe(thread.id);
});
afterEach(() => { cleanup(); vi.clearAllMocks(); useUiStore.setState({ selectedThreadId: null }); });

it('shows the CHECK workflow and findings without changing the selected thread', async () => {
  const { result } = renderHook(() => useWorkbench());
  await waitFor(() => expect(result.current.selectedThread?.id).toBe(thread.id));
  await waitFor(() => expect(result.current.runs[thread.id]).toBeNull());
  // The native integration tests validate the full run/claim payloads. This
  // boundary test checks that returned identities replace the visible old run.
  const run = { id: 'checked-run', threadId: thread.id, steps: [] } as unknown as PersistedRun;
  const finding = { fingerprint: 'revenue-conflict' } as Finding;
  const block = {
    id: 'check-block', canonical: { canonical: { command: 'check' } },
    output: { columns: ['run_id', 'workflow_run_id'], rows: [] },
  } as unknown as TerminalBlock;
  vi.mocked(executeTerminalCommand).mockImplementationOnce(async () => {
    vi.mocked(getLatestRun).mockResolvedValue(run);
    vi.mocked(listFindings).mockResolvedValue([finding]);
    return block;
  });
  await act(() => result.current.handleComposerEntry('CORE CHECK quarterly_close', { command: 'CORE CHECK quarterly_close', translated: false, mode: 'command' }, 0));
  expect(result.current.selectedThreadId).toBe(thread.id);
  expect(result.current.runs[thread.id]?.id).toBe(run.id);
  expect(result.current.findings[thread.id]).toEqual([finding]);
  expect(result.current.blocks[thread.id]).toEqual([block]);
  expect(listFindings).toHaveBeenLastCalledWith(run.id);
});
