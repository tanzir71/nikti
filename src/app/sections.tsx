import { MessageSquareText } from 'lucide-react';
import type { ThreadSummary } from '@contracts/index';
import { Button, EmptyState, SearchInput } from '@/ui';
import { elapsed } from '@/modules/desk/data';
import { useState } from 'react';

export function ThreadDirectory({
  threads,
  select,
}: {
  threads: ThreadSummary[];
  select: (id: string | null) => void;
}) {
  const [query, search] = useState('');
  const matches = threads.filter(t =>
    t.title.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()),
  );
  return (
    <div className="module-body">
      <div className="module-list">
        <section>
          <SearchInput
            placeholder="Find a thread"
            aria-label="Find a thread"
            value={query}
            onChange={e => search(e.target.value)}
          />
          <Button variant="primary" onClick={() => select(null)}>
            New thread
          </Button>
        </section>
        {matches.map(thread => (
          <button key={thread.id} onClick={() => select(thread.id)}>
            <MessageSquareText />
            <span dir="auto">{thread.title}</span>
            <time>{elapsed(Date.parse(thread.updated_at) / 1000)}</time>
          </button>
        ))}
        {!matches.length && (
          <EmptyState
            title={query ? 'No matching threads' : 'No threads yet'}
            detail={
              query
                ? 'Try another title.'
                : 'Start with a question on your Desk.'
            }
          />
        )}
      </div>
    </div>
  );
}
