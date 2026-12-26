import { syncPublicSource } from '@/lib/ipc';
import type { ReadinessAction } from '@/features/readiness/readiness-checklist';
import { useEffect, useMemo, useState } from 'react';
import type { EdgeReviewOutcome, EgressSummary, Finding, InferenceStatus, NewThreadInput, ModelEdgeReview, PersistedRun, PinnedViewRefresh, PromptViewPlan, PromotedView, ReindexStatus, TerminalBlock, ThreadSummary } from '@contracts/index';
import { type CommandPreview } from '@/lib/commands';
import { createThread, dismissFinding, executeTerminalCommand, getEgressSummary, getHealth, getInferenceStatus, getLatestRun, getReindexStatus, isDesktopRuntime, listThreads, listFindings, listModelEdgeReviews, listPromotedViews, listTerminalBlocks, onInferenceStatusChanged, onReindexStatusChanged, runPreflight, runDetection, replayPinnedRun, saveReportExport, pinTerminalBlock, planPromptView, promoteTerminalBlock, reviewModelEdge, refreshPinnedThread, setThreadPinned } from '@/lib/ipc';
import { useUiStore } from '@/store/ui-store';
import { sortThreads } from '@/features/threads/utils';
import { errorMessage } from '@/features/shared/utils';
import { afterNextPaint } from '@/features/shared/utils';

const IDLE_REINDEX: ReindexStatus = {
  state: 'idle',
  message: 'Search index is ready',
};

const DISABLED_INFERENCE: InferenceStatus = {
  state: 'disabled',
  message: 'No inference model is configured. Deterministic features remain available.',
  providerLabel: null,
  providerTier: null,
  model: null,
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: ['narration', 'model-assisted extraction'],
  contextLength: null,
  plainChatAvailable: false,
  jsonSchemaAvailable: false,
  toolCallingAvailable: false,
  toolCallShape: 'broken',
  checkedAt: null,
};

export function useWorkbench() {
  const [threads, setThreads] = useState<ThreadSummary[]>([]);
  const [reindex, setReindex] = useState<ReindexStatus>(IDLE_REINDEX);
  const [inference, setInference] = useState<InferenceStatus>(DISABLED_INFERENCE);
  const [inferenceNotice, setInferenceNotice] = useState<string | null>(null);
  const [egressSummary, setEgressSummary] = useState<EgressSummary | null>(null);
  const [health, setHealth] = useState('Checking native services…');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [blocks, setBlocks] = useState<Record<string, TerminalBlock[]>>({});
  const [paintDurations, setPaintDurations] = useState<Record<string, number>>({});
  const [runs, setRuns] = useState<Record<string, PersistedRun | null>>({});
  const [findings, setFindings] = useState<Record<string, Finding[]>>({});
  const [pinnedRefreshes, setPinnedRefreshes] = useState<
    Record<string, PinnedViewRefresh | null>
  >({});
  const [promotedViews, setPromotedViews] = useState<Record<string, PromotedView[]>>({});
  const [promotingBlockId, setPromotingBlockId] = useState<string | null>(null);
  const [modelEdgeReviews, setModelEdgeReviews] = useState<ModelEdgeReview[]>([]);
  const [reviewingEdgeKey, setReviewingEdgeKey] = useState<string | null>(null);
  const [promptViewPlans, setPromptViewPlans] = useState<
    Record<string, PromptViewPlan | null>
  >({});
  const [preflightRunning, setPreflightRunning] = useState(false);
  const [syncRunning, setSyncRunning] = useState(false);
  const [detectionRunning, setDetectionRunning] = useState(false);
  const [exportRunning, setExportRunning] = useState(false);
  const [replayRunning, setReplayRunning] = useState(false);
  const [exportNotices, setExportNotices] = useState<Record<string, string>>({});
  const [syncNotices, setSyncNotices] = useState<Record<string, string>>({});
  const selectedThreadId = useUiStore((state) => state.selectedThreadId);
  const setSelectedThreadId = useUiStore((state) => state.setSelectedThreadId);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const setSidebarCollapsed = useUiStore((state) => state.setSidebarCollapsed);
  const evidenceOpen = useUiStore((state) => state.evidenceOpen);
  const setEvidenceOpen = useUiStore((state) => state.setEvidenceOpen);
  const paletteOpen = useUiStore((state) => state.paletteOpen);
  const setPaletteOpen = useUiStore((state) => state.setPaletteOpen);
  const evidenceSelection = useUiStore((state) => state.evidenceSelection);
  const setEvidenceSelection = useUiStore((state) => state.setEvidenceSelection);

  const selectedThread = useMemo(
    () => threads.find((thread) => thread.id === selectedThreadId) ?? null,
    [selectedThreadId, threads],
  );
  const selectedRunId = selectedThread ? runs[selectedThread.id]?.id ?? null : null;

  useEffect(() => {
    if (!isDesktopRuntime() || !inference.egressActive) {
      setEgressSummary(null);
      return;
    }
    let active = true;
    getEgressSummary(selectedRunId)
      .then((summary) => {
        if (active) setEgressSummary(summary);
      })
      .catch((summaryError: unknown) => {
        if (active) setError(errorMessage(summaryError));
      });
    return () => {
      active = false;
    };
  }, [inference, selectedRunId]);

  useEffect(() => {
    let active = true;
    let unlistenReindex: (() => void) | undefined;
    let unlistenInference: (() => void) | undefined;
    async function load() {
      if (!isDesktopRuntime()) {
        if (active) {
          setHealth('Browser preview · native services unavailable');
          setLoading(false);
        }
        return;
      }
      try {
        const [nextThreads, nextHealth, nextReindex, nextInference] = await Promise.all([
          listThreads(),
          getHealth(),
          getReindexStatus(),
          getInferenceStatus(),
        ]);
        if (!active) return;
        setThreads(nextThreads);
        setHealth(nextHealth);
        setReindex(nextReindex);
        setInference(nextInference);
        if (
          selectedThreadId &&
          !nextThreads.some((thread) => thread.id === selectedThreadId)
        ) {
          setSelectedThreadId(nextThreads[0]?.id ?? null);
        }
        [unlistenReindex, unlistenInference] = await Promise.all([
          onReindexStatusChanged(setReindex),
          onInferenceStatusChanged(setInference),
        ]);
        const [latestReindex, latestInference] = await Promise.all([
          getReindexStatus(),
          getInferenceStatus(),
        ]);
        if (active) {
          setReindex(latestReindex);
          setInference(latestInference);
        }
      } catch (loadError) {
        if (active) setError(errorMessage(loadError));
      } finally {
        if (active) setLoading(false);
      }
    }
    void load();
    return () => {
      active = false;
      unlistenReindex?.();
      unlistenInference?.();
    };
  }, [selectedThreadId, setSelectedThreadId]);

  useEffect(() => {
    if (!selectedThreadId || !isDesktopRuntime()) return;
    let active = true;
    getLatestRun(selectedThreadId)
      .then(async (run) => {
        if (active) {
          setRuns((current) => ({ ...current, [selectedThreadId]: run }));
        }
        const runFindings = run ? await listFindings(run.id) : [];
        if (active) {
          setFindings((current) => ({
            ...current,
            [selectedThreadId]: runFindings,
          }));
        }
      })
      .catch((runError: unknown) => {
        if (active) setError(errorMessage(runError));
      });
    listTerminalBlocks(selectedThreadId)
      .then((items) => {
        if (active) {
          setBlocks((current) => ({ ...current, [selectedThreadId]: items }));
        }
      })
      .catch((blockError: unknown) => {
        if (active) setError(errorMessage(blockError));
      });
    listPromotedViews(selectedThreadId)
      .then((items) => {
        if (active) {
          setPromotedViews((current) => ({ ...current, [selectedThreadId]: items }));
        }
      })
      .catch((viewError: unknown) => {
        if (active) setError(errorMessage(viewError));
      });
    listModelEdgeReviews()
      .then((items) => {
        if (active) setModelEdgeReviews(items);
      })
      .catch((reviewError: unknown) => {
        if (active) setError(errorMessage(reviewError));
      });
    return () => {
      active = false;
    };
  }, [selectedThreadId]);

  useEffect(() => {
    const threadId = selectedThread?.id;
    if (!threadId || !selectedThread.pinned || !isDesktopRuntime()) {
      if (threadId) {
        setPinnedRefreshes((current) => ({ ...current, [threadId]: null }));
      }
      return;
    }
    let active = true;
    refreshPinnedThread(threadId)
      .then(async (refresh) => {
        if (active) {
          setPinnedRefreshes((current) => ({ ...current, [threadId]: refresh }));
        }
        if (active && refresh?.block.canonical.canonical.command === 'check' && refresh.block.output.columns.includes('workflow_run_id')) {
          const run = await getLatestRun(threadId);
          const runFindings = run ? await listFindings(run.id) : [];
          if (active) {
            setRuns((current) => ({ ...current, [threadId]: run }));
            setFindings((current) => ({ ...current, [threadId]: runFindings }));
          }
        }
      })
      .catch((refreshError: unknown) => {
        if (active) setError(errorMessage(refreshError));
      });
    return () => {
      active = false;
    };
  }, [selectedThread?.id, selectedThread?.pinned]);

  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent) {
      const target = event.target;
      const isTyping =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen(true);
      } else if (
        (event.metaKey || event.ctrlKey) &&
        event.shiftKey &&
        event.key.toLowerCase() === 'n'
      ) {
        event.preventDefault();
        setCreating(true);
      } else if (
        (event.metaKey || event.ctrlKey) &&
        event.key === '\\'
      ) {
        event.preventDefault();
        setEvidenceOpen(!evidenceOpen);
      } else if (!isTyping && ['j', 'k'].includes(event.key) && threads.length > 0) {
        event.preventDefault();
        const index = Math.max(
          0,
          threads.findIndex((thread) => thread.id === selectedThreadId),
        );
        const delta = event.key === 'j' ? 1 : -1;
        const next = threads[(index + delta + threads.length) % threads.length];
        setSelectedThreadId(next.id);
        setCreating(false);
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    evidenceOpen,
    selectedThreadId,
    setEvidenceOpen,
    setPaletteOpen,
    setSelectedThreadId,
    threads,
  ]);

  async function handleCreate(input: NewThreadInput) {
    try {
      setError(null);
      const thread = await createThread(input);
      setThreads((current) => [thread, ...current]);
      setSelectedThreadId(thread.id);
      setCreating(false);
    } catch (createError) {
      setError(errorMessage(createError));
    }
  }

  async function handlePin(thread: ThreadSummary) {
    try {
      const updated = await setThreadPinned(thread.id, !thread.pinned);
      setThreads((current) =>
        current
          .map((item) => (item.id === updated.id ? updated : item))
          .sort(sortThreads),
      );
    } catch (pinError) {
      setError(errorMessage(pinError));
    }
  }

  async function handleComposerEntry(
    input: string,
    preview: CommandPreview,
    enteredAt: number,
  ) {
    if (!selectedThread) return;
    try {
      setError(null);
      if (preview.mode === 'view') {
        const plan = await planPromptView(selectedThread.id, input);
        setPromptViewPlans((current) => ({
          ...current,
          [selectedThread.id]: plan,
        }));
        if (plan.block) {
          const plannedBlock = plan.block;
          setBlocks((current) => ({
            ...current,
            [selectedThread.id]: [
              ...(current[selectedThread.id] ?? []),
              plannedBlock,
            ],
          }));
          await afterNextPaint();
          setPaintDurations((current) => ({
            ...current,
            [plannedBlock.id]: Math.max(0, Math.round(performance.now() - enteredAt)),
          }));
          setThreads(await listThreads());
        }
        return;
      }
      const block = await executeTerminalCommand(
        selectedThread.id,
        input,
        preview.command,
      );
      setBlocks((current) => ({
        ...current,
        [selectedThread.id]: [...(current[selectedThread.id] ?? []), block],
      }));
      if (block.canonical.canonical.command === 'check' && block.output.columns.includes('workflow_run_id')) {
        const run = await getLatestRun(selectedThread.id);
        const runFindings = run ? await listFindings(run.id) : [];
        setRuns((current) => ({ ...current, [selectedThread.id]: run }));
        setFindings((current) => ({ ...current, [selectedThread.id]: runFindings }));
      }
      await afterNextPaint();
      setPaintDurations((current) => ({
        ...current,
        [block.id]: Math.max(0, Math.round(performance.now() - enteredAt)),
      }));
      setThreads(await listThreads());
    } catch (commandError) {
      setError(errorMessage(commandError));
      throw commandError;
    }
  }

  async function handlePinBlock(thread: ThreadSummary, blockId: string) {
    try {
      setError(null);
      await pinTerminalBlock(thread.id, blockId);
      setThreads(await listThreads());
    } catch (pinError) {
      setError(errorMessage(pinError));
    }
  }

  async function handlePromoteBlock(thread: ThreadSummary, blockId: string) {
    setPromotingBlockId(blockId);
    try {
      setError(null);
      const promoted = await promoteTerminalBlock(thread.id, blockId);
      setPromotedViews((current) => ({
        ...current,
        [thread.id]: [
          ...(current[thread.id] ?? []).filter(
            (item) => item.sourceBlockId !== promoted.sourceBlockId,
          ),
          promoted,
        ],
      }));
    } catch (promoteError) {
      setError(errorMessage(promoteError));
    } finally {
      setPromotingBlockId(null);
    }
  }

  async function handleModelEdgeReview(reviewKey: string, outcome: EdgeReviewOutcome) {
    setReviewingEdgeKey(reviewKey);
    try {
      setError(null);
      await reviewModelEdge(reviewKey, outcome);
      setModelEdgeReviews((current) =>
        current.filter((review) => review.reviewKey !== reviewKey),
      );
    } catch (reviewError) {
      setError(errorMessage(reviewError));
    } finally {
      setReviewingEdgeKey(null);
    }
  }

  async function handlePreflight(thread: ThreadSummary) {
    setPreflightRunning(true);
    setError(null);
    try {
      const run = await runPreflight(thread.id);
      setRuns((current) => ({ ...current, [thread.id]: run }));
      setFindings((current) => ({ ...current, [thread.id]: [] }));
    } catch (preflightError) {
      setError(errorMessage(preflightError));
    } finally {
      setPreflightRunning(false);
    }
  }

  async function handleDetection(thread: ThreadSummary) {
    if (detectionRunning) return;
    setDetectionRunning(true);
    setError(null);
    try {
      const currentRun = runs[thread.id] ?? await runPreflight(thread.id);
      const reviewed = await runDetection(currentRun.id);
      const detectedFindings = await listFindings(reviewed.id);
      setRuns((current) => ({ ...current, [thread.id]: reviewed }));
      setFindings((current) => ({
        ...current,
        [thread.id]: detectedFindings,
      }));
    } catch (detectionError) {
      setError(errorMessage(detectionError));
    } finally {
      setDetectionRunning(false);
    }
  }

  async function handleExport(thread: ThreadSummary) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setExportRunning(true);
    setError(null);
    try {
      const saved = await saveReportExport(currentRun.id, `${thread.title} surveillance report`);
      if (!saved) return;
      const updated = await getLatestRun(thread.id);
      setRuns((current) => ({ ...current, [thread.id]: updated }));
      setExportNotices((current) => ({
        ...current,
        [thread.id]: `Saved ${saved.files.length} files to ${saved.directory}`,
      }));
    } catch (exportError) {
      setError(errorMessage(exportError));
    } finally {
      setExportRunning(false);
    }
  }

  async function handlePinnedReplay(thread: ThreadSummary) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setReplayRunning(true);
    setError(null);
    try {
      const replayed = await replayPinnedRun(currentRun.id);
      const replayedFindings = await listFindings(replayed.id);
      setRuns((current) => ({ ...current, [thread.id]: replayed }));
      setFindings((current) => ({ ...current, [thread.id]: replayedFindings }));
      setExportNotices((current) => ({
        ...current,
        [thread.id]: 'Pinned snapshot replayed with byte-identical findings.',
      }));
    } catch (replayError) {
      setError(errorMessage(replayError));
    } finally {
      setReplayRunning(false);
    }
  }

  async function handleFindingDismissal(
    thread: ThreadSummary,
    fingerprint: string,
    reason: string,
  ) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setError(null);
    try {
      await dismissFinding(currentRun.id, fingerprint, reason);
      const updated = await listFindings(currentRun.id);
      setFindings((current) => ({ ...current, [thread.id]: updated }));
    } catch (dismissError) {
      setError(errorMessage(dismissError));
      throw dismissError;
    }
  }

  const pinned = threads.filter((thread) => thread.pinned);
  async function handleReadinessAction(action: ReadinessAction) {
    if (action === 'import_portfolio' || action === 'index_documents') {
      setCreating(true);
    } else if (action === 'adjust_query') {
      document.querySelector<HTMLTextAreaElement>('.composer textarea')?.focus();
    } else if (!selectedThread) {
      setCreating(true);
    } else if (action === 'run_detection') {
      await handleDetection(selectedThread);
    } else if (action === 'sync_sources') {
      const latest = blocks[selectedThread.id]?.at(-1);
      const text = latest?.canonical.canonicalText ?? selectedThread.scope;
      const publicScope = /\b(SEC|LEI|FX|ETIMAD|SANCTIONS):([^\s|]+)/iu.exec(text);
      if (publicScope) {
        const sources: Record<string, string> = { SEC: 'sec_edgar', LEI: 'gleif', FX: 'ecb_fx', ETIMAD: 'etimad', SANCTIONS: 'opensanctions' };
        setSyncRunning(true); setError(null);
        try {
          const synced = await syncPublicSource(sources[publicScope[1].toUpperCase()], { entity: publicScope[2], forceRefresh: true, offline: false });
          setSyncNotices((current) => ({ ...current, [selectedThread.id]: synced.check.notCheckedReason ?? `${synced.claimCount} public claims cached. Rerun the command to use the new snapshot.` }));
        } catch (error) { setError(errorMessage(error)); }
        finally { setSyncRunning(false); }
        return;
      }
      setCreating(true);
    }
  }
  const recent = threads.filter((thread) => !thread.pinned);

  return {
    handleReadinessAction,
    selectedThreadId,
    setSelectedThreadId,
    sidebarCollapsed,
    setSidebarCollapsed,
    evidenceOpen,
    setEvidenceOpen,
    paletteOpen,
    setPaletteOpen,
    evidenceSelection,
    setEvidenceSelection,
    selectedThread,
    pinned,
    recent,
    threads,
    reindex,
    inference,
    setInference,
    inferenceNotice,
    setInferenceNotice,
    egressSummary,
    health,
    loading,
    error,
    setError,
    creating,
    setCreating,
    blocks,
    paintDurations,
    runs,
    findings,
    pinnedRefreshes,
    promotedViews,
    promotingBlockId,
    modelEdgeReviews,
    reviewingEdgeKey,
    promptViewPlans,
    preflightRunning,
    syncRunning,
    detectionRunning,
    exportRunning,
    replayRunning,
    exportNotices,
    syncNotices,
    handleCreate,
    handlePin,
    handleComposerEntry,
    handlePinBlock,
    handlePromoteBlock,
    handleModelEdgeReview,
    handlePreflight,
    handleDetection,
    handleExport,
    handlePinnedReplay,
    handleFindingDismissal
  };
}
