import type { SkillManifest, ThreadSummary } from '@contracts/index';
import { BookOpenCheck, ChevronRight, Plus, Search, Sparkles } from 'lucide-react';
import { useEffect, useState } from 'react';

import { ThreadGlyph } from '@/components/threads/thread-list';
import { isDesktopRuntime, listSkills } from '@/lib/ipc';

interface CommandPaletteProps {
  threads: ThreadSummary[];
  onClose: () => void;
  onCreate: () => void;
  onSelect: (id: string) => void;
  onBrowseSkills: () => void;
  onRunSkill: (skill: SkillManifest) => void;
}

export function CommandPalette({ threads, onClose, onCreate, onSelect, onBrowseSkills, onRunSkill }: CommandPaletteProps) {
  const [query, setQuery] = useState('');
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  const normalized = query.toLocaleLowerCase();
  const filtered = threads.filter((thread) => `${thread.title} ${thread.scope} ${thread.period ?? ''}`.toLocaleLowerCase().includes(normalized));
  const filteredSkills = skills
    .filter((skill) => `${skill.title} ${skill.keywords.join(' ')}`.toLocaleLowerCase().includes(normalized))
    .slice(0, 6);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    void listSkills().then(setSkills).catch(() => setSkills([]));
  }, []);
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
          {filteredSkills.length > 0 && <span className="palette-label">Skills</span>}
          {filteredSkills.map((skill) => (
            <button type="button" key={skill.id} onClick={() => {
              onRunSkill(skill);
              onClose();
            }}>
              <Sparkles /><span><strong>{skill.title}</strong><small>{skill.description}</small></span><ChevronRight />
            </button>
          ))}
          <button type="button" onClick={onBrowseSkills}><BookOpenCheck /><span><strong>See all skills</strong><small>Browse the complete local skill catalogue</small></span></button>
          {filtered.length > 0 && <span className="palette-label">Threads</span>}
          {filtered.map((thread) => (
            <button type="button" key={thread.id} onClick={() => onSelect(thread.id)}><ThreadGlyph kind={thread.kind} /><span><strong>{thread.title}</strong><small>{thread.scope}{thread.period ? ` · ${thread.period}` : ''}</small></span><ChevronRight /></button>
          ))}
          {query && filtered.length === 0 && <div className="palette-empty">No matching threads. Search covers titles, scopes, and periods.</div>}
        </div>
        <div className="palette-footer"><span><kbd>↑</kbd><kbd>↓</kbd> navigate</span><span><kbd>Enter</kbd> open</span><span>Local thread metadata only</span></div>
      </div>
    </div>
  );
}
