import { elapsed } from '@/modules/desk/data';
import type { ThreadKind, ThreadSummary } from '@contracts/index';
import {
  Activity,
  Archive,
  FileDiff,
  Pin,
  PinOff,
  Terminal,
  Waypoints,
} from 'lucide-react';

interface ThreadGroupProps {
  label?: string;
  threads: ThreadSummary[];
  selectedThreadId: string | null;
  onSelect: (id: string) => void;
  onPin: (thread: ThreadSummary) => Promise<void>;
  onDelete: (thread: ThreadSummary) => Promise<void>;
  fixed?: boolean;
  collapsed?: boolean;
}

export function ThreadGroup({
  label,
  threads,
  selectedThreadId,
  onSelect,
  onPin,
  onDelete,
  fixed = false,
  collapsed = false,
}: ThreadGroupProps) {
  if (threads.length === 0) return null;
  return (
    <section className={fixed ? 'thread-group pinned' : 'thread-group'}>
      {label && <h2>{label}</h2>}
      <div className="thread-list">
        {threads.map(thread => (
          <div
            className={
              thread.id === selectedThreadId
                ? 'thread-row selected'
                : 'thread-row'
            }
            key={thread.id}
          >
            <button
              className="thread-open"
              type="button"
              title={thread.title}
              onClick={() => onSelect(thread.id)}
            >
              {fixed ? <Pin /> : <ThreadGlyph kind={thread.kind} />}
              {!collapsed && (
                <span className="thread-copy">
                  <strong>{thread.title}</strong>
                </span>
              )}
              {!collapsed && (
                <time dateTime={thread.updated_at}>
                  {elapsed(Date.parse(thread.updated_at) / 1000)}
                </time>
              )}
            </button>
            {!collapsed && (
              <>
                <button
                  className="thread-pin"
                  type="button"
                  aria-label={
                    thread.pinned
                      ? `Unpin ${thread.title}`
                      : `Pin ${thread.title}`
                  }
                  onClick={() => void onPin(thread)}
                >
                  {thread.pinned ? <PinOff /> : <Pin />}
                </button>
                <button
                  className="thread-delete"
                  type="button"
                  aria-label={`Archive ${thread.title}`}
                  onClick={() => void onDelete(thread)}
                >
                  <Archive />
                </button>
              </>
            )}
          </div>
        ))}
      </div>
    </section>
  );
}

export function ThreadGlyph({ kind }: { kind: ThreadKind }) {
  const icons = {
    surveillance: <Activity />,
    terminal: <Terminal />,
    view: <Waypoints />,
    review: <FileDiff />,
  };
  return <span className={`thread-glyph ${kind}`}>{icons[kind]}</span>;
}
