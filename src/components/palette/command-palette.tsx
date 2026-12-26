import type { SkillManifest, ThreadSummary } from '@contracts/index';
import {
  BookOpenCheck,
  Building2,
  ChevronRight,
  Plus,
  Search,
  Sparkles,
} from 'lucide-react';
import {
  type ReactNode,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react';

import {
  pages,
  settingsTabs,
  type SettingsTab,
  type Page,
} from '@/app/navigation';
import type { DeskData } from '@/modules/desk/data';
import { ThreadGlyph } from '@/components/threads/thread-list';
import { isDesktopRuntime, listSkills } from '@/lib/ipc';

const mnemonics = [
  'DATASET',
  'DES',
  'FA',
  'CP',
  'VS',
  'CYCLE',
  'CONC',
  'COVERAGE',
  'REPORT',
  'DOC',
  'CHECK',
  'RECON',
  'SOURCES',
  'TRACE',
  'FRESH',
  'DIFF',
  'WHY',
  'VERIFY',
];

interface CommandPaletteProps {
  onCommand?: (command: string) => void;
  onNavigate?: (page: Page) => void;
  onSettings?: (tab: SettingsTab) => void;
  companies?: DeskData['companies'];
  onCompany?: (id: string) => void;
  threads: ThreadSummary[];
  onClose: () => void;
  onCreate: () => void;
  onSelect: (id: string) => void;
  onBrowseSkills: () => void;
  onRunSkill: (skill: SkillManifest) => void;
}

type Choice = {
  id: string;
  title: string;
  icon?: ReactNode;
  detail?: string;
  hint?: ReactNode;
  symbol?: string | null;
  open: () => void;
};

export function CommandPalette({
  onCommand,
  onNavigate,
  onSettings,
  companies = [],
  onCompany,
  threads,
  onClose,
  onCreate,
  onSelect,
  onBrowseSkills,
  onRunSkill,
}: CommandPaletteProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const selected = useRef<HTMLButtonElement>(null);
  const listId = useId();
  const [query, setQuery] = useState('');
  const [highlight, setHighlight] = useState<string>();
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  const normalized = query.trim().toLowerCase();
  const matches = (text: string) => text.toLowerCase().includes(normalized);

  useLayoutEffect(() => {
    const modal = dialog.current;
    if (modal?.showModal) modal.showModal();
    else modal?.setAttribute('open', '');
    search.current?.focus();
    return () => modal?.close?.();
  }, []);
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    void listSkills()
      .then(items => {
        if (active) setSkills(items);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const actions: Choice[] = [
    {
      id: 'new',
      title: 'New thread',
      detail: 'Ask a question, paste a table or type a command',
      icon: <Plus />,
      hint: <kbd>Ctrl ⇧ N</kbd>,
      open: onCreate,
    },
    {
      id: 'browse',
      title: 'See all skills',
      detail: 'Browse the local skill catalogue',
      icon: <BookOpenCheck />,
      open: onBrowseSkills,
    },
  ];
  const groups: { name: string; items: Choice[]; compact?: boolean }[] = [
    { name: 'Actions', items: actions.filter(item => matches(item.title)) },
    {
      name: 'Terminal commands',
      compact: true,
      items: onCommand
        ? mnemonics.filter(matches).map(command => ({
            id: 'command/' + command,
            title: command,
            open: () => {
              onClose();
              onCommand(command);
            },
          }))
        : [],
    },
    {
      name: 'Pages',
      items:
        normalized && onNavigate
          ? (Object.keys(pages) as Page[]).filter(matches).map(page => {
              const Icon = pages[page];
              return {
                id: 'page/' + page,
                title: page,
                icon: <Icon />,
                hint: <ChevronRight />,
                open: () => {
                  onClose();
                  onNavigate(page);
                },
              };
            })
          : [],
    },
    {
      name: 'Watchlist',
      items:
        normalized && onCompany
          ? companies
              .filter(
                company =>
                  matches(company.name) ||
                  (company.symbol && matches(company.symbol)),
              )
              .map(company => ({
                id: 'company/' + company.id,
                title: company.name,
                symbol: company.symbol,
                icon: <Building2 />,
                hint: <ChevronRight />,
                open: () => {
                  onClose();
                  onCompany(company.id);
                },
              }))
          : [],
    },
    {
      name: 'Settings',
      items:
        normalized && onSettings
          ? settingsTabs
              .filter(
                tab =>
                  matches(tab) ||
                  (normalized.startsWith('settings ') &&
                    matches('Settings ' + tab)),
              )
              .map(tab => ({
                id: 'settings/' + tab,
                title: tab,
                icon: <pages.Settings />,
                hint: <ChevronRight />,
                open: () => {
                  onClose();
                  onSettings(tab);
                },
              }))
          : [],
    },
    {
      name: 'Skills',
      items: skills
        .filter(skill => matches([skill.title, ...skill.keywords].join(' ')))
        .slice(0, 6)
        .map(skill => ({
          id: 'skill/' + skill.id,
          title: skill.title,
          detail: skill.description,
          icon: <Sparkles />,
          hint: <ChevronRight />,
          open: () => {
            onClose();
            onRunSkill(skill);
          },
        })),
    },
    {
      name: 'Threads',
      items: threads
        .filter(thread =>
          matches([thread.title, thread.scope, thread.period].join(' ')),
        )
        .map(thread => ({
          id: 'thread/' + thread.id,
          title: thread.title,
          detail: [thread.scope, thread.period].filter(Boolean).join(' · '),
          icon: <ThreadGlyph kind={thread.kind} />,
          hint: <ChevronRight />,
          open: () => onSelect(thread.id),
        })),
    },
  ];
  const options = groups.flatMap(group => group.items);
  const current =
    options.find(item => item.id === highlight) ??
    options.find(
      item =>
        item.title.toLowerCase() === normalized ||
        item.symbol?.toLowerCase() === normalized,
    ) ??
    options[0];
  const activeIndex = options.indexOf(current);
  const activeId = current ? listId + '-option-' + activeIndex : undefined;
  useLayoutEffect(() => {
    selected.current?.scrollIntoView?.({ block: 'nearest' });
  }, [activeIndex, current?.id, normalized]);

  return (
    <dialog
      ref={dialog}
      className="command-palette"
      aria-modal="true"
      aria-label="Find anything"
      onCancel={event => {
        event.preventDefault();
        onClose();
      }}
      onMouseDown={event => {
        if (event.target !== event.currentTarget) return;
        const bounds = event.currentTarget.getBoundingClientRect();
        if (
          event.clientX < bounds.left ||
          event.clientX > bounds.right ||
          event.clientY < bounds.top ||
          event.clientY > bounds.bottom
        )
          onClose();
      }}
      onKeyDown={event => {
        if (event.nativeEvent.isComposing || event.key === 'Process') return;
        if (event.key === 'Escape') {
          event.preventDefault();
          onClose();
        } else if (
          (event.ctrlKey || event.metaKey) &&
          event.shiftKey &&
          event.key.toLowerCase() === 'n'
        ) {
          event.preventDefault();
          if (!event.repeat) onCreate();
        } else if (event.key === 'Enter') {
          event.preventDefault();
          if (!event.repeat) current?.open();
        } else if (
          (event.key === 'ArrowDown' || event.key === 'ArrowUp') &&
          options.length
        ) {
          event.preventDefault();
          const delta = event.key === 'ArrowDown' ? 1 : -1;
          setHighlight(
            options[(activeIndex + delta + options.length) % options.length].id,
          );
        }
      }}
    >
      <div className="palette-search">
        <Search />
        <input
          ref={search}
          value={query}
          role="combobox"
          aria-label="Find in this workspace"
          aria-controls={listId}
          aria-expanded="true"
          aria-autocomplete="list"
          aria-activedescendant={activeId}
          onChange={event => {
            setQuery(event.target.value);
            setHighlight(undefined);
          }}
          placeholder={
            onNavigate && onCompany
              ? 'Find a page, company, thread or command…'
              : 'Find a thread or action…'
          }
        />
        <kbd>Esc</kbd>
      </div>
      <div
        className="palette-body"
        role="listbox"
        aria-label="Search results"
        id={listId}
      >
        {groups.map(
          group =>
            group.items.length > 0 && (
              <div role="group" aria-label={group.name} key={group.name}>
                <span aria-hidden="true" className="palette-label">
                  {group.name}
                </span>
                <div
                  className={group.compact ? 'palette-mnemonics' : undefined}
                  role="presentation"
                >
                  {group.items.map(item => (
                    <button
                      key={item.id}
                      className={
                        !group.compact && !item.detail
                          ? 'palette-short'
                          : undefined
                      }
                      id={item === current ? activeId : undefined}
                      type="button"
                      role="option"
                      aria-selected={item === current}
                      tabIndex={-1}
                      ref={item === current ? selected : undefined}
                      onMouseDown={event => event.preventDefault()}
                      onClick={item.open}
                    >
                      {item.icon}
                      {group.compact ? (
                        item.title
                      ) : (
                        <span>
                          <strong dir="auto">{item.title}</strong>
                          {item.detail && (
                            <small dir="auto">{item.detail}</small>
                          )}
                        </span>
                      )}
                      {item.symbol && <code>{item.symbol}</code>}
                      {item.hint}
                    </button>
                  ))}
                </div>
              </div>
            ),
        )}
      </div>
      {!options.length && (
        <div className="palette-empty" role="status">
          No matches. Try a shorter name or another command.
        </div>
      )}
      <div className="palette-footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> navigate
        </span>
        <span>
          <kbd>Enter</kbd> open
        </span>
        <span>On this device</span>
      </div>
    </dialog>
  );
}
