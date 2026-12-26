import { Pin, PinOff } from 'lucide-react';
import type { ThreadSummary } from '@contracts/index';
import { ThreadGlyph } from '@/features/threads/thread-glyph';
import { relativeTime } from '@/features/threads/utils';

export function ThreadGroup({
  label,
  threads,
  selectedThreadId,
  onSelect,
  onPin,
  fixed = false,
  collapsed = false,
}: {
  label?: string;
  threads: ThreadSummary[];
  selectedThreadId: string | null;
  onSelect: (id: string) => void;
  onPin: (thread: ThreadSummary) => Promise<void>;
  fixed?: boolean;
  collapsed?: boolean;
}) {
  if (threads.length === 0) return null;
  return (
    <section className={fixed ? 'thread-group fixed' : 'thread-group'}>
      {label && <h2>{label}</h2>}
      <div className="thread-list">
        {threads.map((thread) => (
          <div
            className={
              thread.id === selectedThreadId ? 'thread-row selected' : 'thread-row'
            }
            key={thread.id}
          >
            <button
              className="thread-open"
              type="button"
              title={collapsed ? thread.title : undefined}
              onClick={() => onSelect(thread.id)}
            >
              <ThreadGlyph kind={thread.kind} />
              {!collapsed && (
                <span className="thread-copy">
                  <strong>{thread.title}</strong>
                  <small>
                    {thread.scope} · {relativeTime(thread.updated_at)}
                  </small>
                </span>
              )}
            </button>
            {!collapsed && (
              <button
                className="thread-pin"
                type="button"
                aria-label={thread.pinned ? `Unpin ${thread.title}` : `Pin ${thread.title}`}
                onClick={() => void onPin(thread)}
              >
                {thread.pinned ? <PinOff /> : <Pin />}
              </button>
            )}
          </div>
        ))}
      </div>
    </section>
  );
}
