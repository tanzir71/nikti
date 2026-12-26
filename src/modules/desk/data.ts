import { desktop as invoke } from '@/lib/ipc';
import { useCallback, useEffect, useState } from 'react';
import { isDesktopRuntime } from '@/lib/ipc';

export interface DeskReview {
  runId: string;
  findingId: string | null;
  at: number;
}

export interface DeskChange {
  id: string;
  kind: 'document' | 'finding' | 'run' | 'call';
  companyId: string | null;
  title: string;
  symbol: string | null;
  detail: string;
  status: string;
  threadId: string | null;
  review?: Omit<DeskReview, 'at'>;
  at: number;
}
export type Freshness = {
  status: 'Current' | 'Expected' | 'Due' | 'Late';
  nextPeriod: string;
  expected: string;
  lagDays: number;
};
export interface DeskData {
  freshness?: Record<string, Freshness>;
  lastOpen: number | null;
  companies: Array<{
    id: string;
    name: string;
    symbol: string | null;
    changes: number;
    review?: boolean;
    latest: number | null;
  }>;
  changes: DeskChange[];
  pendingCalls?: number;
  schedule: Array<{
    kind?: 'thread' | 'workflow' | 'call';
    threadId: string;
    title: string;
    at: number;
  }>;
  claims: number;
  workflows: number;
  publicRequests: number | null;
}

export function useDeskData(workspace: string, ready: boolean) {
  const [visit] = useState(() => Math.floor(Date.now() / 1000));
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision(n => n + 1), []);
  const [snapshot, setSnapshot] = useState<{
    workspace: string;
    data?: DeskData;
    error?: string;
  }>();
  useEffect(() => {
    // A sample reset can replace all records without changing the workspace ID.
    if (!ready || !isDesktopRuntime()) {
      setSnapshot(undefined);
      return;
    }
    setSnapshot(previous =>
      previous?.workspace === workspace && previous.data ? previous : undefined,
    );
    let current = true;
    const midnight = new Date();
    midnight.setHours(0, 0, 0, 0);
    void invoke<DeskData>('desk_changes_since', {
      lastOpen: null,
      visit,
      today: midnight.getTime() / 1000,
    })
      .then(data => {
        if (current) setSnapshot({ workspace, data });
      })
      .catch((error: unknown) => {
        if (current)
          setSnapshot({
            workspace,
            error: String(error) || 'Local data unavailable',
          });
      });
    return () => {
      current = false;
    };
  }, [workspace, ready, revision, visit]);
  const active =
    ready && snapshot?.workspace === workspace ? snapshot : undefined;
  return { data: active?.data, error: active?.error, refresh };
}

export function elapsed(stamp: number) {
  const seconds = Math.max(0, Math.floor(Date.now() / 1000 - stamp));
  if (seconds < 60) return 'now';
  if (seconds < 3600) return Math.floor(seconds / 60) + 'm';
  if (seconds < 86400) return Math.floor(seconds / 3600) + 'h';
  return new Date(stamp * 1000).toLocaleDateString(
    'en-GB',
    seconds < 604800
      ? { weekday: 'short' }
      : { month: 'short', day: 'numeric' },
  );
}
export function clockTime(stamp: number) {
  return new Date(stamp * 1000).toLocaleTimeString('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
  });
}
