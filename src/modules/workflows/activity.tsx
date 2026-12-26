import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { listen } from '@tauri-apps/api/event';
import { X } from 'lucide-react';
import { EmptyState, IconButton, SegmentedControl } from '@/ui';
import { FolderActivity } from '@/modules/library/library';
import { elapsed, type DeskData } from '@/modules/desk/data';
import { reviewWorkflow } from './model';

type Row = {
  kind: string;
  id: string;
  title: string;
  status: string;
  at: number;
  thread: string | null;
};
const filters = ['Needs you', 'Running', 'Failed', 'Done'] as const;
function group(item: Row) {
  if (['failed', 'error', 'cancelled'].includes(item.status)) return 'Failed';
  if (['needs_you', 'review', 'partial'].includes(item.status))
    return 'Needs you';
  if (['running', 'pending', 'planned', 'enriching'].includes(item.status))
    return 'Running';
  return 'Done';
}

export function Activity({
  data,
  close,
  select,
  library,
  report,
  call,
}: {
  call: (id: string) => void;
  data?: DeskData;
  close: () => void;
  select: (id: string) => void;
  library: () => void;
  report: (id: string) => void;
}) {
  const [rows, set] = useState<Row[]>([]);
  const [error, fail] = useState('');
  const [filter, choose] = useState<(typeof filters)[number]>('Needs you');
  useEffect(() => {
    let active = true;
    const reload = () =>
      void invoke<Row[]>('activity_list')
        .then(items => {
          if (active) set(items);
        })
        .catch(e => {
          if (active) fail(String(e));
        });
    reload();
    const stops = [
      'workflow-changed',
      'document-artifacts-updated',
      'automation-event',
      'shelf-changed',
    ].map(name => listen(name, reload));
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') close();
    };
    window.addEventListener('keydown', key);
    return () => {
      active = false;
      window.removeEventListener('keydown', key);
      for (const stop of stops) void stop.then(remove => remove());
    };
  }, [close]);
  const items = rows.filter(row => group(row) === filter);
  return (
    <div
      className="activity-backdrop"
      onMouseDown={e => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <aside
        className="activity-sheet"
        role="dialog"
        aria-modal="true"
        aria-label="Activity"
      >
        <header>
          <h2>Activity</h2>
          <IconButton label="Close activity" onClick={close}>
            <X />
          </IconButton>
        </header>
        <SegmentedControl
          label="Filter activity"
          value={filter}
          onChange={choose}
          options={filters.map(label => ({ label, value: label }))}
        />
        {error && <p role="alert">{error}</p>}
        <div className="module-list">
          {items.map(row => (
            <button
              key={row.kind + row.id}
              disabled={!row.thread && row.kind === 'sweep'}
              onClick={() => {
                close();
                if (row.kind === 'workflow') reviewWorkflow(row.id);
                else if (row.kind === 'call') call(row.id);
                else if (row.kind === 'report' && row.id) report(row.id);
                else if (row.thread) select(row.thread);
                else library();
              }}
            >
              <div>
                <strong>{row.title}</strong>
                <p>
                  {row.kind} · {row.status.replaceAll('_', ' ')}
                </p>
              </div>
              <time>{elapsed(row.at)}</time>
            </button>
          ))}
          {!items.length && (
            <EmptyState
              title="Nothing here"
              detail="Updates appear as work progresses."
            />
          )}
          {(filter === 'Needs you' || filter === 'Done') && (
            <FolderActivity data={data} needsReview={filter === 'Needs you'} />
          )}
        </div>
      </aside>
    </div>
  );
}
