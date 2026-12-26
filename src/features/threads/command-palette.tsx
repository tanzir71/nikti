import { ChevronRight, ListFilter, Plus, Search } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CommandDescriptor, ThreadSummary } from '@contracts/index';
import { isDesktopRuntime, terminalCatalogue } from '@/lib/ipc';
import { ThreadGlyph } from '@/features/threads/thread-glyph';

export function CommandPalette({
  threads,
  onClose,
  onCreate,
  onSelect,
  scope,
}: {
  threads: ThreadSummary[];
  onClose: () => void;
  onCreate: () => void;
  onSelect: (id: string) => void;
  scope?: string;
}) {
  const [query, setQuery] = useState('');
  const [catalogue, setCatalogue] = useState<CommandDescriptor[]>([]);
  const [catalogueError, setCatalogueError] = useState<string | null>(null);
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    void terminalCatalogue().then((commands) => { if (active) setCatalogue(commands); }, () => { if (active) setCatalogueError('Command catalogue unavailable. Enter a command in the terminal.'); });
    return () => { active = false; };
  }, []);
  const filtered = threads.filter((thread) =>
    `${thread.title} ${thread.scope} ${thread.period ?? ''}`.toLowerCase().includes(query.toLowerCase()),
  );
  useEffect(() => {
    function escape(event: globalThis.KeyboardEvent) {
      if (event.key === 'Escape') onClose();
    }
    window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [onClose]);
  return (
    <div className="palette-backdrop" role="presentation" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div className="command-palette" role="dialog" aria-modal="true" aria-label="Find threads and commands">
        <div className="palette-search"><Search /><input autoFocus value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Find a thread or action…" /><kbd>Esc</kbd></div>
        <div className="palette-body">
          <span className="palette-label">Actions</span>
          <button type="button" onClick={onCreate}><Plus /><span><strong>New thread</strong><small>Start surveillance, review, command, or view work</small></span><kbd>Ctrl ⇧ N</kbd></button>
          <button type="button"><ListFilter /><span><strong>Filter findings</strong><small>Available after a run produces findings</small></span></button>
          {filtered.length > 0 && <span className="palette-label">Threads</span>}
          {filtered.map((thread) => (
            <button type="button" key={thread.id} onClick={() => onSelect(thread.id)}><ThreadGlyph kind={thread.kind} /><span><strong>{thread.title}</strong><small>{thread.scope}{thread.period ? ` · ${thread.period}` : ''}</small></span><ChevronRight /></button>
          ))}
          {catalogueError && <p role="status">{catalogueError}</p>}
          {catalogue.length > 0 && <span className="palette-label">Commands · select to edit and review</span>}
          {catalogue.filter((entry) => `${entry.mnemonic} ${entry.description}`.toLowerCase().includes(query.toLowerCase())).map((entry) => <button type="button" key={entry.mnemonic} disabled={!scope} onClick={() => {
            window.dispatchEvent(new CustomEvent('terminal-command-selected', { detail: entry.example })); onClose();
          }}><span><strong>{entry.syntax}</strong><small>{entry.description}</small></span></button>)}
          {query && filtered.length === 0 && !catalogue.some((entry) => `${entry.mnemonic} ${entry.description}`.toLowerCase().includes(query.toLowerCase())) && <div className="palette-empty">No matching threads or commands.</div>}
        </div>
        <div className="palette-footer"><span><kbd>Tab</kbd> navigate</span><span><kbd>Enter</kbd> select</span><span>{scope ? 'Commands open for review' : 'Open a thread to use commands'}</span></div>
      </div>
    </div>
  );
}
