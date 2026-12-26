import { useEffect, useState } from 'react';
import type {
  InferenceStatus,
  ReindexStatus,
  ThreadSummary,
} from '@contracts/index';
import { errorMessage } from '@/lib/error-message';
import {
  getHealth,
  getInferenceStatus,
  getReindexStatus,
  isDesktopRuntime,
  listThreads,
  onInferenceStatusChanged,
  onReindexStatusChanged,
} from '@/lib/ipc';
import { useUiStore } from '@/store/ui-store';

const IDLE_REINDEX: ReindexStatus = {
  state: 'idle',
  message: 'Search index is ready',
};

const DISABLED_INFERENCE: InferenceStatus = {
  state: 'disabled',
  message:
    'No language model is configured. Deterministic analysis and public data remain available.',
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

// WorkspaceEntry mounts a fresh shell for every switch, including sample resets.
export function useWorkspaceStartup(
  select: (id: string | null) => void,
  report: (message: string) => void,
) {
  const [threads, setThreads] = useState<ThreadSummary[]>([]);
  const [reindex, setReindex] = useState<ReindexStatus>(IDLE_REINDEX);
  const [inference, setInference] =
    useState<InferenceStatus>(DISABLED_INFERENCE);
  const [health, setHealth] = useState('Checking native services…');
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    if (!isDesktopRuntime()) {
      setHealth('Browser preview · native services unavailable');
      setLoading(false);
      return;
    }

    let active = true;
    const subscriptions: Array<() => void> = [];

    async function watch<T>(
      listen: (receive: (value: T) => void) => Promise<() => void>,
      read: () => Promise<T>,
      update: (value: T) => void,
    ) {
      // Subscribe first so there is no gap between a snapshot and live updates.
      let revision = 0;
      try {
        const stop = await listen(value => {
          revision++;
          if (active) update(value);
        });
        if (!active) {
          stop();
          return;
        }
        subscriptions.push(stop);
      } catch (reason) {
        if (!active) return;
        report(errorMessage(reason));
      }
      const atRead = revision;
      const value = await read();
      if (active && atRead === revision) update(value);
    }

    async function loadThreads() {
      const items = await listThreads();
      if (!active) return;
      setThreads(items);
      const selected = useUiStore.getState().selectedThreadId;
      if (selected && !items.some(thread => thread.id === selected))
        select(null);
    }

    async function loadHealth() {
      try {
        const status = await getHealth();
        if (active) setHealth(status);
      } catch (reason) {
        if (active) setHealth('unavailable');
        throw reason;
      }
    }

    void Promise.allSettled([
      loadThreads(),
      loadHealth(),
      watch<ReindexStatus>(
        onReindexStatusChanged,
        getReindexStatus,
        setReindex,
      ),
      watch<InferenceStatus>(
        onInferenceStatusChanged,
        getInferenceStatus,
        setInference,
      ),
    ]).then(results => {
      if (!active) return;
      const errors = results.flatMap(result =>
        result.status === 'rejected' ? [errorMessage(result.reason)] : [],
      );
      if (errors.length) report([...new Set(errors)].join(' · '));
      setLoading(false);
    });

    return () => {
      active = false;
      for (const stop of subscriptions) stop();
    };
  }, [select, report]);

  return {
    threads,
    setThreads,
    reindex,
    health,
    inference,
    setInference,
    loading,
  };
}
