import {
  SavedPreview,
  type BrowserPreview,
} from '@/modules/pilot/browser-preview';
import { TableReader, type TableEvidence } from './table-reader';
import { Workflow as WorkflowIcon } from 'lucide-react';
import {
  readerTargets,
  type DocumentTarget,
  type Passage,
  type ReaderLocation,
} from './reader-target';
import { RecordReader } from './record-reader';
import { SheetReader } from './sheet-reader';
import { startWorkflow } from '@/modules/workflows/model';
import { desktop as invoke } from '@/lib/ipc';
import { listen } from '@tauri-apps/api/event';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  ArrowLeft,
  Bookmark,
  ChevronLeft,
  ChevronRight,
  Folder,
  Upload,
  X,
} from 'lucide-react';
import type { BBox, LibraryPassage, ThreadSummary } from '@contracts/index';
import { TopBar } from '@/app/top-bar';
import {
  Button,
  Dialog,
  EmptyState,
  IconButton,
  Panel,
  SearchInput,
  SegmentedControl,
  Tag,
} from '@/ui';
import { extractPdfText } from '@/lib/pdf';
import {
  EvidencePdfPreview,
  EvidencePdfSource,
} from '@/components/evidence/evidence-pdf-preview';
import type { DeskData } from '@/modules/desk/data';

export interface ShelfItem {
  id: string;
  title: string;
  companyId: string | null;
  company: string;
  kind: string;
  origin: string;
  period: string | null;
  added: number | null;
  opens: number;
  hash: string;
  pages: number | null;
  page: number | null;
  bbox: BBox | null;
  figure: string | null;
  sentence: string;
  magnitude: string | null;
}
interface ImportStep {
  observationHash?: string | null;
  session: string;
  source: string;
  hash: string;
  action: string;
  target: string;
  result: string;
  at: number;
}
interface ReaderData {
  browserPreview?: BrowserPreview | null;
  canRecognize?: boolean;
  hasOcr?: boolean;
  tableEvidence?: TableEvidence | null;
  passages: Passage[];
  history: ImportStep[];
}
interface FolderInfo {
  id: string;
  directory: string;
}
interface Receipt {
  id: string;
  name: string;
  result: string;
  detail: string | null;
  createdAt: number;
  undone: boolean;
}

const weekAgo = () => Date.now() / 1000 - 7 * 86400;
const collections = [
  'Everything',
  'Filings',
  'Transcripts',
  'Calls',
  'My uploads',
  'Open data',
] as const;
const tabs = ['Explore', 'Files', 'Sources'] as const;
const ordering = ['Biggest change', 'Newest', 'Most opened'] as const;
const options = <T extends string>(labels: readonly T[]) =>
  labels.map(label => ({ label, value: label }));
type ShelfFilter = {
  group: string;
  collection: (typeof collections)[number];
  query: string;
  order: (typeof ordering)[number];
};

const groupId = (file: ShelfItem) =>
  file.companyId
    ? 'company/' + file.companyId
    : file.origin === 'Public source'
      ? 'public'
      : 'unassigned';

function groupLabel(file: ShelfItem) {
  return groupId(file) === 'public' ? 'Macro and reference' : file.company;
}

function filterKey(view: ShelfFilter) {
  return JSON.stringify([view.group, view.collection, view.query, view.order]);
}

function fileCount(n: number) {
  return n.toLocaleString('en-US') + (n === 1 ? ' file' : ' files');
}

function refreshTime(group: ShelfItem[]) {
  let at = 0;
  for (const file of group) at = Math.max(at, file.added ?? 0);
  return at
    ? ' · refreshed ' +
        new Date(at * 1000).toLocaleTimeString('en-GB', {
          hour: '2-digit',
          minute: '2-digit',
        })
    : '';
}

function groupSummary(group: ShelfItem[]) {
  const first = group.find(f => f.figure);
  if (first) return first.sentence;
  if (groupId(group[0]) === 'public') {
    const labels = [...new Set(group.map(f => f.title.split(' · ')[0]))].slice(
      0,
      4,
    );
    return labels.join(' · ');
  }
  return group[0].sentence;
}

function filingLabel(file: ShelfItem) {
  if (file.period) return file.period;
  switch (file.kind) {
    case 'data':
      return 'Open data';
    case 'upload':
      return 'Upload';
    case 'call':
      return 'Call';
    case 'filing':
      return 'Filing';
    case 'transcript':
      return 'Transcript';
    default:
      return file.kind;
  }
}

function collected(file: ShelfItem, collection: string) {
  if (collection === 'Everything') return true;
  if (collection === 'My uploads') return file.origin === 'Upload';
  if (collection === 'Open data') return file.origin === 'Public source';
  return file.kind + 's' === collection.toLowerCase();
}

function groupFiles(files: ShelfItem[], key: (f: ShelfItem) => string) {
  const groups = new Map<string, ShelfItem[]>();
  for (const file of files) {
    const label = key(file);
    if (!groups.has(label)) groups.set(label, []);
    groups.get(label)!.push(file);
  }
  return [...groups];
}

function versionKey(file: ShelfItem) {
  // Only collapse explicit revision or copy suffixes. Keep fiscal years,
  // periods, extensions and source collections distinct.
  const title = file.title
    .normalize()
    .toLowerCase()
    .replace(
      /(?:[ _.-]+(?:v|rev(?:ision)?)[ _.-]*\d{1,3}| +\(\d{1,3}\))(?=\.[a-z0-9]+$)/,
      '',
    );
  return JSON.stringify([
    file.companyId,
    file.kind,
    file.origin,
    title,
    file.period,
  ]);
}

export function Library({
  initialDocument,
  freshness,
  filingSearch,
  notices,
  onActivity,
  onRefresh,
  onPlan,
  onThread,
  children,
  sources,
  sample,
}: {
  initialDocument?: DocumentTarget;
  freshness?: DeskData['freshness'];
  filingSearch?: { documents: ReadonlySet<string>; returnToThread: () => void };
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  onPlan: (question: string) => Promise<void>;
  onThread?: (thread: ThreadSummary) => void;
  children: ReactNode;
  sources: boolean;
  sample: boolean;
}) {
  const [tab, choose] = useState<(typeof tabs)[number]>(
    sources ? 'Sources' : filingSearch || initialDocument ? 'Files' : 'Explore',
  );
  const [order, setOrder] = useState<(typeof ordering)[number]>(
    filingSearch ? 'Newest' : 'Biggest change',
  );
  const [filters, setFilters] = useState<ShelfFilter[]>([]);
  const [saving, setSaving] = useState(false);
  const [collection, filter] = useState<ShelfFilter['collection']>(
    filingSearch ? 'Filings' : 'Everything',
  );
  const [chosenCompany, focus] = useState<string>();
  const [query, ask] = useState('');
  const [items, setItems] = useState<ShelfItem[]>([]);
  const [results, setResults] = useState<Passage[]>();
  const [external, setExternal] = useState<LibraryPassage[]>([]);
  const [reading, read] = useState<DocumentTarget | undefined>(initialDocument);
  const [revision, setRevision] = useState(0);
  const [folders, showFolders] = useState(false);
  const [message, notify] = useState('');
  const [busy, setBusy] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const lastRequest = useRef<DocumentTarget | undefined>(undefined);
  useEffect(() => {
    let live = true;
    const requested = initialDocument !== lastRequest.current;
    if (requested && initialDocument) {
      // Pilot may ask for another page while the Library is already open.
      // Keep the current shelf filters for the return trip.
      read(initialDocument);
      notify('');
    }
    void invoke<ShelfItem[]>('shelf_list')
      .then(list => {
        if (!live) return;
        setItems(list);
        lastRequest.current = initialDocument;
        if (requested && initialDocument &&
          !list.some(file => file.id === initialDocument.id)) {
          notify('This file is no longer available in the Library.');
          read(current => current === initialDocument ? undefined : current);
        }
      })
      .catch(e => {
        if (live) notify(String(e));
      });
    return () => {
      live = false;
    };
  }, [revision, initialDocument]);
  useEffect(() => {
    let live = true;
    void invoke<ShelfFilter[]>('shelf_filters', { filter: null, save: null })
      .then(rows => {
        if (live) setFilters(rows ?? []);
      })
      .catch(e => {
        if (live) notify(String(e));
      });
    return () => {
      live = false;
    };
  }, []);
  useEffect(() => {
    const stop = listen('shelf-changed', () => setRevision(n => n + 1));
    return () => {
      void stop.then(remove => remove());
    };
  }, []);
  useEffect(() => {
    const text = query.trim();
    setResults(undefined);
    setExternal([]);
    if (!text) return;
    let active = true;
    const timer = window.setTimeout(() => {
      void invoke<Passage[]>('shelf_search', { query: text })
        .then(matches => {
          if (active) setResults(matches);
        })
        .catch(e => {
          if (active) notify(String(e));
        });
      if (!sample)
        void invoke<LibraryPassage[]>('library_search', {
          query: text,
          filter: null,
          k: 8,
        })
          .then(list => {
            if (active) setExternal(list);
          })
          .catch(() => undefined);
    }, 300);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [query, sample, revision]);

  async function upload(files: File[]) {
    if (!files.length) return;
    setBusy(true);
    notify('');
    const issues: string[] = [];
    for (const file of files) {
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        const text = file.name.toLowerCase().endsWith('.pdf')
          ? await extractPdfText(bytes)
          : { pageCount: null, chunks: null };
        const imported = await invoke<{ id: string; existing: boolean }>(
          'shelf_import',
          {
            name: file.name,
            bytes: Array.from(bytes),
            company: selectedGroup?.companyId ?? null,
            ...text,
          },
        );
        if (imported.existing && files.length === 1) read({ id: imported.id });
      } catch (error) {
        issues.push(file.name + ' · ' + String(error));
      }
    }
    notify(issues.join(' · '));
    setBusy(false);
    setRevision(n => n + 1);
    onRefresh();
  }

  const groups = groupFiles(items, groupId);
  const figures = /[0-9]+(?:[.,][0-9]+)*%?/g;
  const requested = query.match(figures) ?? [];
  const containsFigures = (text: string) =>
    requested.every(literal => (text.match(figures) ?? []).includes(literal));
  const hits = new Map<string, Passage[]>();
  for (const hit of results ?? []) {
    if (!containsFigures(hit.text)) continue;
    const pages = hits.get(hit.documentId) ?? [];
    pages.push(hit);
    hits.set(hit.documentId, pages);
  }
  const matches = new Map(
    [...hits].map(([id, pages]) => [id, pages[0]] as const),
  );
  const linkedCompanies = new Set(
    items
      .filter(f => f.companyId && filingSearch?.documents.has(f.id))
      .map(groupId),
  );
  const company =
    chosenCompany ??
    (linkedCompanies.size === 1 ? [...linkedCompanies][0] : '');
  const filesByGroup = new Map(groups.map(([id, group]) => [id, group[0]]));
  const selectedGroup = filesByGroup.get(company);
  const expectedFiling = selectedGroup?.companyId
    ? freshness?.[selectedGroup.companyId]
    : undefined;
  const needsFiling =
    expectedFiling &&
    (expectedFiling.status === 'Due' || expectedFiling.status === 'Late') &&
    (collection === 'Everything' || collection === 'Filings') &&
    !query.trim() &&
    !items.some(
      f =>
        groupId(f) === company &&
        f.kind === 'filing' &&
        f.period?.endsWith(expectedFiling.nextPeriod),
    );
  const currentView: ShelfFilter = {
    group: company,
    collection,
    query: query.trim(),
    order,
  };
  const hasFilter = !!(
    company ||
    currentView.query ||
    collection !== 'Everything' ||
    order !== 'Biggest change'
  );
  const activeFilter = filterKey(currentView);
  const saved = filters.some(view => filterKey(view) === activeFilter);
  function filterName(view: ShelfFilter) {
    const first = filesByGroup.get(view.group);
    const name = first
      ? groupLabel(first)
      : view.group.replace(/^company\//, '');
    return [name, view.collection, view.query].filter(Boolean).join(' · ');
  }
  function restore(view: ShelfFilter) {
    focus(view.group);
    ask(view.query);
    setOrder(view.order);
    filter(view.collection);
    notify('');
  }
  async function updateFilter(view: ShelfFilter, save: boolean) {
    if (saving) return;
    setSaving(true);
    try {
      setFilters(
        await invoke<ShelfFilter[]>('shelf_filters', { filter: view, save }),
      );
      notify('');
    } catch (e) {
      notify(String(e));
    } finally {
      setSaving(false);
    }
  }
  const shownExternal = company || collection !== 'Everything' ? [] : external;
  const files = items.filter(
    f =>
      collected(f, collection) &&
      (!company || company === groupId(f)) &&
      (!query.trim() ||
        matches.has(f.id) ||
        [groupLabel(f), f.title, f.sentence]
          .join(' ')
          .toLowerCase()
          .includes(query.trim().toLowerCase())),
  );
  files.sort(
    (a, b) =>
      (order === 'Biggest change'
        ? Number(b.magnitude) - Number(a.magnitude)
        : order === 'Most opened'
          ? b.opens - a.opens
          : 0) || (b.added ?? 0) - (a.added ?? 0),
  );
  const picked = items.find(f => f.id === reading?.id);
  function open(file: ShelfItem) {
    read({ id: file.id, match: matches.get(file.id) });
  }
  const lacksFigure =
    requested.length > 0 &&
    !files.some(f => matches.has(f.id) || containsFigures(f.sentence)) &&
    !shownExternal.some(p => containsFigures(p.text));
  const cited = files.filter(f => matches.has(f.id));
  return (
    <>
      <TopBar
        title="Library"
        meta={
          fileCount(items.length) +
          ' · ' +
          items
            .filter(f => (f.added ?? 0) > weekAgo())
            .length.toLocaleString('en-US') +
          ' new this week'
        }
        onActivity={onActivity}
        notices={notices}
      >
        {filingSearch && (
          <Button variant="ghost" onClick={filingSearch.returnToThread}>
            <ArrowLeft />
            Back to thread
          </Button>
        )}
        {!picked &&
          tab !== 'Sources' &&
          hasFilter &&
          (saved ? (
            <Button
              variant="ghost"
              disabled={!!company && !selectedGroup}
              onClick={() =>
                startWorkflow(
                  'When a file arrives in a watched folder, check ' +
                    filterName(currentView) +
                    ' · ' +
                    order,
                  selectedGroup?.companyId,
                )
              }
            >
              <WorkflowIcon /> Make this a workflow
            </Button>
          ) : (
            <Button
              variant="ghost"
              disabled={saving}
              onClick={() => void updateFilter(currentView, true)}
            >
              <Bookmark /> Save filter
            </Button>
          ))}
        <Button disabled={sample} onClick={() => showFolders(true)}>
          <Folder />
          Watch a folder
        </Button>
        <input
          hidden
          ref={picker}
          type="file"
          accept=".pdf,.docx,.xlsx"
          multiple
          onChange={event => {
            void upload([...(event.target.files ?? [])]);
            event.target.value = '';
          }}
        />
        <Button
          disabled={busy}
          variant="primary"
          onClick={() => picker.current?.click()}
        >
          <Upload />
          {busy ? 'Adding…' : 'Add files'}
        </Button>
      </TopBar>
      {message && (
        <p role="status" className="table-note">
          {message}
        </p>
      )}
      {picked ? (
        <Reader
          key={picked.id}
          file={picked}
          onThread={sample ? undefined : onThread}
          onIndexed={() => setRevision(n => n + 1)}
          target={reading}
          hits={hits.get(picked.id) ?? []}
          onClose={() => {
            read(undefined);
            setRevision(n => n + 1);
          }}
        />
      ) : (
        <>
          <div className="library-tools">
            <SegmentedControl
              label="Library view"
              options={options(tabs)}
              value={tab}
              onChange={choose}
            />
            <SearchInput
              autoFocus={!!filingSearch}
              value={query}
              onChange={e => {
                ask(e.target.value);
                if (tab === 'Sources') choose('Explore');
              }}
              placeholder="Ask the library, or search titles"
            />
            <span>Order</span>
            <SegmentedControl
              label="Order files"
              options={options(ordering)}
              value={order}
              onChange={setOrder}
            />
          </div>
          {tab === 'Sources' ? (
            children
          ) : (
            <div className="shelf">
              <aside>
                <h2 className="type-mono-meta">Collection</h2>
                {collections.map(label => (
                  <button
                    key={label}
                    aria-pressed={collection === label}
                    onClick={() => filter(label)}
                  >
                    {label}
                    <code>
                      {items
                        .filter(f => collected(f, label))
                        .length.toLocaleString('en-US')}
                    </code>
                  </button>
                ))}
                {groups.some(([, group]) => group[0].companyId) && (
                  <h2 className="type-mono-meta">Company</h2>
                )}
                {groups
                  .filter(([, group]) => !!group[0].companyId)
                  .map(([name, group]) => (
                    <button
                      key={name}
                      aria-pressed={company === name}
                      onClick={() => focus(company === name ? '' : name)}
                    >
                      <span title={group[0].company}>{group[0].company}</span>
                      <code
                        data-filing={
                          freshness?.[group[0].companyId ?? '']?.status
                        }
                      >
                        {freshness?.[
                          group[0].companyId ?? ''
                        ]?.status.toLowerCase() ?? group.length}
                      </code>
                    </button>
                  ))}
                {!!filters.length && (
                  <>
                    <h2 className="type-mono-meta">Saved filters</h2>
                    {filters.map(view => {
                      const label = filterName(view);
                      const key = filterKey(view);
                      return (
                        <div key={key} className="shelf-filter">
                          <button
                            aria-pressed={key === activeFilter}
                            title={label + ' · ' + view.order}
                            onClick={() => restore(view)}
                          >
                            <span>
                              {label}
                              <small>{view.order}</small>
                            </span>
                          </button>
                          <IconButton
                            label={'Remove filter ' + label}
                            disabled={saving}
                            onClick={() => void updateFilter(view, false)}
                          >
                            <X />
                          </IconButton>
                        </div>
                      );
                    })}
                  </>
                )}
                {hasFilter && (
                  <button
                    className="shelf-clear"
                    onClick={() =>
                      restore({
                        group: '',
                        collection: 'Everything',
                        order: 'Biggest change',
                        query: '',
                      })
                    }
                  >
                    Clear filters
                  </button>
                )}
              </aside>
              <div className="shelf-results">
                {needsFiling && (
                  <div className="shelf-expected">
                    <span data-filing={expectedFiling.status}>
                      {expectedFiling.status}
                    </span>
                    <span>
                      No filing found for the period ending{' '}
                      {expectedFiling.nextPeriod}. Based on past filings, the
                      expected date is {expectedFiling.expected}.
                    </span>
                    <Button
                      disabled={busy}
                      onClick={() => picker.current?.click()}
                    >
                      Add filing
                    </Button>
                  </div>
                )}
                {results &&
                  ((!files.length && !shownExternal.length) || lacksFigure) && (
                    <section className="gap-card">
                      <strong>Not in what we have</strong>
                      <p>
                        {lacksFigure
                          ? 'I couldn’t find that figure on an indexed page.'
                          : 'No matching files were found.'}
                      </p>
                      <div>
                        <Button onClick={() => choose('Sources')}>
                          Fetch from an enabled source
                        </Button>
                        <Button
                          variant="ghost"
                          onClick={() =>
                            void onPlan(query)
                              .then(() => notify('Added to call plan.'))
                              .catch(e => notify(String(e)))
                          }
                        >
                          Add to call plan
                        </Button>
                      </div>
                    </section>
                  )}
                {cited.length > 0 && tab === 'Explore' && (
                  <section
                    className="shelf-answer"
                    aria-label="Matching passages"
                  >
                    <h2>
                      {cited.length} {cited.length === 1 ? 'file' : 'files'}{' '}
                      with cited passages
                    </h2>
                    {cited.map(file => (
                      <div key={file.id}>
                        <strong>{file.title}</strong>
                        {hits.get(file.id)?.map((hit, index) => (
                          <button
                            key={index}
                            onClick={() =>
                              read({ id: file.id, match: hit })
                            }
                          >
                            <Tag>Page {hit.page}</Tag>
                            <span dir="auto">{hit.text}</span>
                          </button>
                        ))}
                      </div>
                    ))}
                  </section>
                )}
                {items.length > 0 && !files.length && !query.trim() && (
                  <EmptyState
                    title="No files match these filters"
                    detail="Choose another collection or company to broaden the search."
                  />
                )}
                {!items.length && (
                  <EmptyState
                    title="No files yet"
                    detail="Add a PDF, Word document or workbook to start your library."
                  />
                )}
                {tab === 'Explore' ? (
                  groupFiles(files, groupId).map(([name, group]) => (
                    <section key={name} className="shelf-group">
                      <header>
                        <h2>{groupLabel(group[0])}</h2>
                        <span>
                          {fileCount(group.length)}
                          {name === 'public'
                            ? refreshTime(group)
                            : ' · ' +
                              group
                                .filter(f => f.figure)
                                .length.toLocaleString('en-US') +
                              ' with an insight'}
                        </span>
                        {name !== 'public' &&
                          group.some(f => (f.added ?? 0) > weekAgo()) && (
                            <em>
                              {group
                                .filter(f => (f.added ?? 0) > weekAgo())
                                .length.toLocaleString('en-US')}{' '}
                              new
                            </em>
                          )}
                        <button
                          className="text-action"
                          onClick={() => {
                            focus(name);
                            choose('Files');
                          }}
                        >
                          All files <ChevronRight size={12} aria-hidden />
                        </button>
                      </header>
                      <p dir="auto">{groupSummary(group)}</p>
                      <div>
                        {group.slice(0, 5).map(file => (
                          <button
                            className="shelf-file"
                            key={file.id}
                            onClick={() => open(file)}
                          >
                            <strong>
                              {matches.has(file.id)
                                ? 'Page ' + matches.get(file.id)?.page
                                : (file.figure ?? filingLabel(file))}
                            </strong>
                            <span dir="auto">
                              {matches.get(file.id)?.text || file.sentence}
                            </span>
                            <footer data-kind={file.kind} title={file.title}>
                              {file.title}
                            </footer>
                          </button>
                        ))}
                        {group.length > 5 && (
                          <button
                            className="shelf-file shelf-more"
                            onClick={() => {
                              focus(name);
                              choose('Files');
                            }}
                          >
                            <strong>+{group.length - 5}</strong>more files
                          </button>
                        )}
                      </div>
                    </section>
                  ))
                ) : (
                  <Files files={files} open={open} />
                )}
                {shownExternal.map(hit => (
                  <details className="shelf-passage" key={hit.id}>
                    <summary>
                      {hit.title} · {hit.issuer} · page {hit.page}
                    </summary>
                    <p dir="auto">{hit.text}</p>
                  </details>
                ))}
              </div>
            </div>
          )}
        </>
      )}
      {folders && <Folders onClose={() => showFolders(false)} />}
    </>
  );
}

function Files({
  files,
  open,
}: {
  files: ShelfItem[];
  open: (file: ShelfItem) => void;
}) {
  const [expanded, setExpanded] = useState<string>();
  return (
    <table className="record-table library-table">
      <colgroup>
        <col style={{ width: '30%' }} />
        <col />
        <col />
        <col />
        <col />
        <col />
        <col />
      </colgroup>
      <thead>
        <tr>
          {[
            'Name',
            'Company',
            'Kind',
            'Period',
            'Source',
            'Added',
            'Version',
          ].map(name => (
            <th key={name}>{name}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {groupFiles(files, versionKey).map(([key, group]) => {
          const stack = group
            .slice()
            .sort((a, b) => (b.added ?? 0) - (a.added ?? 0));
          return stack
            .slice(0, expanded === key ? stack.length : 1)
            .map((f, index) => (
              <tr key={f.id} onClick={() => open(f)}>
                <td>
                  <button title={f.title}>{f.title}</button>
                </td>
                <td>{groupLabel(f)}</td>
                <td>{f.kind}</td>
                <td>{f.period || '—'}</td>
                <td>{f.origin}</td>
                <td>
                  {f.added && new Date(f.added * 1000).toLocaleDateString()}
                </td>
                <td>
                  {index === 0 && stack.length > 1 ? (
                    <button
                      aria-expanded={expanded === key}
                      aria-label={'Versions of ' + f.title}
                      onClick={event => {
                        event.stopPropagation();
                        setExpanded(expanded === key ? undefined : key);
                      }}
                    >
                      v{stack.length - index}
                      {expanded === key ? ' ▴' : ' ▾'}
                    </button>
                  ) : (
                    'v' + (stack.length - index)
                  )}
                </td>
              </tr>
            ));
        })}
      </tbody>
    </table>
  );
}

function ImportHistory({ steps }: { steps: ImportStep[] }) {
  const sessions = new Map<string, ImportStep[]>();
  for (const step of steps) {
    const entries = sessions.get(step.session) ?? [];
    entries.push(step);
    sessions.set(step.session, entries);
  }
  return (
    <>
      {[...sessions].map(([id, entries]) => (
        <details className="reader-import" key={id}>
          <summary>
            Pilot · {new Date(entries[0].at * 1000).toLocaleString()}
          </summary>
          <p><bdi>{entries[0].source}</bdi></p>
          <ol>
            {entries.map((step, i) => (
              <li key={i}>
                <header>
                  <strong>{step.action.charAt(0).toUpperCase() + step.action.slice(1)}</strong>
                  <time dateTime={new Date(step.at * 1000).toISOString()}>
                    {new Date(step.at * 1000).toLocaleTimeString()}
                  </time>
                </header>
                <p><bdi>{step.target.startsWith('spreadsheet:') ? step.source : step.target}</bdi></p>
                <p>{step.result}</p>
                {step.observationHash && step.hash !== step.observationHash &&
                  !step.result.includes(step.observationHash) && (
                    <details>
                      <summary>{step.action === 'read' ? 'Page SHA-256' : 'Observation SHA-256'}</summary>
                      <code dir="ltr">{step.observationHash}</code>
                    </details>
                  )}
              </li>
            ))}
          </ol>
          <small>
            {entries.some(step => step.target.startsWith('spreadsheet:'))
              ? 'Saved cell values SHA-256'
              : 'Source SHA-256'}
          </small>
          <code>{entries[0].hash}</code>
        </details>
      ))}
    </>
  );
}

function Reader({
  file,
  onThread,
  target,
  hits,
  onIndexed,
  onClose,
}: {
  file: ShelfItem;
  onThread?: (thread: ThreadSummary) => void;
  target?: DocumentTarget;
  hits: Passage[];
  onIndexed: () => void;
  onClose: () => void;
}) {
  const { initial, citation, insight, matches, pages } = readerTargets(file, target, hits);
  const [position, setPosition] = useState<{
    request?: DocumentTarget;
    location: ReaderLocation;
  }>();
  const focus = position && position.request === target ? position.location : initial;
  const { page } = focus;
  function select(location: ReaderLocation) {
    setPosition({ request: target, location });
  }
  const [recognizing, setRecognizing] = useState(false);
  const [
    { passages, history, tableEvidence, canRecognize, hasOcr, browserPreview },
    setData,
  ] = useState<ReaderData>({
    passages: [],
    history: [],
  });
  const [error, setError] = useState('');
  useEffect(() => {
    let live = true;
    void invoke<ReaderData>('shelf_open', { id: file.id })
      .then(data => {
        if (live) setData(data);
      })
      .catch(e => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [file.id]);
  async function recognize() {
    if (recognizing || !canRecognize) return;
    setRecognizing(true);
    setError('');
    try {
      const data = await invoke<ReaderData>('shelf_recognize', { id: file.id });
      setData(data);
      onIndexed();
      if (data.passages.length && focus.kind !== 'citation')
        select({ ...data.passages[0], kind: 'passage', index: 0 });
    } catch (e) {
      setError(String(e));
    } finally {
      setRecognizing(false);
    }
  }
  const records = file.id.startsWith('reference-document:');
  const sheet =
    file.id.startsWith('workbook:sha256:') ||
    file.id === 'sample-portfolio-workbook';
  const cached =
    !sheet && !!file.pages && !/\.(xlsx|docx|txt|wav)$/i.test(file.title);
  const pdfPage = cached && page > 0 && page <= (file.pages ?? 0);
  const showPage = (number: number) => select(pages.get(number) ?? { kind: 'page', page: number });
  const citationFor = (spot: ReaderLocation) => ({
    documentId: file.id,
    page: spot.page,
    backendRecordId: spot.kind === 'citation' ? (target?.record ?? file.id) : file.id,
    recordAsOf: new Date((file.added ?? 0) * 1000).toISOString(),
    bbox: spot.bbox ?? { x1: 0, y1: 0, x2: 0, y2: 0 },
  });
  const content = (
    <div className="library-reader">
      <aside>
        <Button variant="ghost" onClick={onClose}>
          <ArrowLeft />
          Back to library
        </Button>
        <h2>{file.title}</h2>
        <small>
          {groupLabel(file)} · {file.origin}
        </small>
        {cached && citation && (
          <button className="reader-location" aria-pressed={focus.kind === 'citation'}
            onClick={() => select(citation)}>
            <span className="type-mono-meta">Cited source · Page {citation.page}</span>
            <span dir="auto">{citation.text || citation.figure}</span>
          </button>
        )}
        {cached && matches.map(match => (
          <button className="reader-location" key={match.index}
            aria-pressed={focus.kind === 'match' && focus.index === match.index}
            onClick={() => select(match)}>
            <span className="type-mono-meta">Search match · Page {match.page}</span>
            <span dir="auto">{match.text}</span>
          </button>
        ))}
        {tableEvidence ? (
          <>
            <Tag>Saved table</Tag>
            <small>
              {tableEvidence.excel
                ? 'Saved Excel values. Changes to the workbook do not update this copy.'
                : 'Text from a public page. The original formatting may differ.'}
            </small>
          </>
        ) : records ? (
          <>
            <Tag>Saved records</Tag>
            <small>Values and units as provided by the source.</small>
            <code>{file.hash}</code>
          </>
        ) : sheet ? (
          <small>
            Saved cell values · Formulas and external links stay inactive.
          </small>
        ) : (
          <button
            className="reader-insight"
            aria-pressed={focus.kind === 'insight'}
            onClick={() => select(insight)}
          >
            {file.figure && <strong>{file.figure}</strong>}
            <p dir="auto">{file.sentence}</p>
            {file.page && <Tag>Page {file.page}</Tag>}
          </button>
        )}
        {(hasOcr || canRecognize) && (
          <div className="reader-recognition" aria-busy={recognizing}>
            <small role="status">
              {recognizing
                ? 'Reading scanned pages on this computer…'
                : hasOcr && passages.length
                  ? 'Text recognized on this computer. Check figures against the scan.'
                  : hasOcr
                    ? 'The text was too uncertain to show here. Check the original scan.'
                    : 'There is no searchable text. Scanned pages can be read on this computer.'}
            </small>
            {canRecognize && (
              <Button disabled={recognizing} onClick={() => void recognize()}>
                {recognizing
                  ? 'Reading…'
                  : hasOcr
                    ? 'Retry text recognition'
                    : 'Read scanned pages'}
              </Button>
            )}
          </div>
        )}
        {error && <p role="alert">{error}</p>}
        <ImportHistory steps={history} />
        {cached && pages.size > 0 && (
          <div className="reader-thumbnails">
            {[...pages.entries()]
              .filter(([n]) => n > 0 && n <= (file.pages ?? 0))
              .map(([number, first]) => {
                const spot = number === page ? focus : first;
                return (
                  <div key={number}>
                    <EvidencePdfPreview
                      citation={citationFor(spot)}
                      excerpt={spot.text}
                      figure={spot.figure}
                      thumbnail
                    />
                    <button
                      aria-pressed={number === page}
                      onClick={() => select(spot)}
                    >
                      Page {number}
                    </button>
                  </div>
                );
              })}
          </div>
        )}
        {!tableEvidence && passages.map((p, i) => (
          <button
            key={i}
            aria-pressed={focus.kind === 'passage' && focus.index === i}
            onClick={() => select({ ...p, kind: 'passage', index: i })}
          >
            Page {p.page} · {p.text.slice(0, 72)}
          </button>
        ))}
      </aside>
      <section data-pdf-reader>
        {pdfPage && (
          <header>
            <IconButton
              label="Previous page"
              disabled={page === 1}
              onClick={() => showPage(page - 1)}
            >
              <ChevronLeft />
            </IconButton>
            Page {page} of {file.pages}
            <IconButton
              label="Next page"
              disabled={page === file.pages}
              onClick={() => showPage(page + 1)}
            >
              <ChevronRight />
            </IconButton>
          </header>
        )}
        {browserPreview && <SavedPreview image={browserPreview} />}
        {tableEvidence && history.length ? (
          <TableReader
            evidence={tableEvidence}
            source={history[0].source}
            hash={history[0].hash}
            focus={target?.record}
            review={onThread ? async (table, row) => {
              const thread = await invoke<ThreadSummary>('review_table_row', {
                document: file.id,
                expectedHash: file.hash,
                table,
                row,
              });
              onThread(thread);
            } : undefined}
          />
        ) : records ? (
          <RecordReader id={file.id} focus={target?.record} />
        ) : sheet ? (
          <SheetReader id={file.id} />
        ) : pdfPage ? (
          <>
            {(focus.kind === 'match' || focus.kind === 'citation') && focus.text && (
              <p className="reader-match" dir="auto">{focus.text}</p>
            )}
            <EvidencePdfPreview
              key={page}
              citation={citationFor(focus)}
              width={720}
              excerpt={focus.text}
              figure={focus.figure}
              reveal
            />
          </>
        ) : (
          <article key={page}>
            {cached && (
              <small>
                Indexed excerpt · This page is unavailable in the saved PDF.
              </small>
            )}
            {passages.some(p => p.page === page)
              ? passages
                  .filter(p => p.page === page)
                  .map((p, i) => (
                    <p key={i} dir="auto">
                      {p.text}
                    </p>
                  ))
              : file.sentence}
          </article>
        )}
      </section>
    </div>
  );
  return cached ? (
    <EvidencePdfSource id={file.id}>{content}</EvidencePdfSource>
  ) : (
    content
  );
}

function Folders({ onClose }: { onClose: () => void }) {
  const [folders, update] = useState<FolderInfo[]>([]);
  const [error, setError] = useState('');
  async function load(command?: string, id?: string) {
    try {
      if (command) await invoke(command, { id });
      update(await invoke<FolderInfo[]>('watch_folder_list'));
    } catch (e) {
      setError(String(e));
    }
  }
  useEffect(() => {
    void load();
  }, []);
  return (
    <Dialog title="Watch a folder" onClose={onClose}>
      <Panel.Body>
        <div className="folder-settings">
          <p>
            New PDF and Word files in the chosen folder are copied into this
            workspace. Review imports or undo them for 30 days in Activity.
          </p>
          {folders.map(folder => (
            <div key={folder.id}>
              {folder.directory}
              <IconButton
                label="Stop watching"
                onClick={() => void load('watch_folder_remove', folder.id)}
              >
                <X />
              </IconButton>
            </div>
          ))}
          {error && <p role="alert">{error}</p>}
          <Button onClick={() => void load('watch_folder_add')}>
            <Folder />
            Choose folder
          </Button>
        </div>
      </Panel.Body>
    </Dialog>
  );
}

export function FolderActivity({
  data,
  needsReview,
}: {
  data?: DeskData;
  needsReview?: boolean;
}) {
  const [rows, update] = useState<Receipt[]>([]);
  const [error, setError] = useState('');
  async function load() {
    try {
      update(
        (await invoke<Receipt[]>('watch_receipts')).filter(
          r =>
            needsReview == null ||
            (r.result === 'review' && !r.undone) === needsReview,
        ),
      );
    } catch (e) {
      setError(String(e));
    }
  }
  useEffect(() => {
    void load();
    let live = true;
    void invoke<ShelfFilter[]>('shelf_filters', { filter: null, save: null })
      .then(rows => {
        if (live) setFilters(rows ?? []);
      })
      .catch(e => {
        if (live) notify(String(e));
      });
    return () => {
      live = false;
    };
  }, []);
  useEffect(() => {
    const stop = listen('shelf-changed', () => void load());
    return () => {
      void stop.then(remove => remove());
    };
  }, [needsReview]);
  async function review(id: string, company: string | null) {
    try {
      await invoke('watch_review', { id, company });
      await load();
    } catch (e) {
      setError(String(e));
    }
  }
  return (
    <>
      {error && <p role="alert">{error}</p>}
      {rows.length > 0 && <h2>Folder imports</h2>}
      {rows.map(row => (
        <section key={row.id}>
          <div>
            <strong>{row.name}</strong>
            <p>
              {row.undone ? 'Undone' : row.result} ·{' '}
              {new Date(row.createdAt * 1000).toLocaleString()}
            </p>
            {!row.undone && row.detail && <p>{row.detail}</p>}
          </div>
          {!row.undone && row.result === 'review' && (
            <select
              aria-label="Assign company"
              defaultValue=""
              onChange={e => void review(row.id, e.target.value)}
            >
              <option disabled value="">
                Company
              </option>
              {data?.companies.map(c => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          )}
          {!row.undone &&
            Date.now() / 1000 - row.createdAt < 2592000 &&
            ['added', 'updated', 'review'].includes(row.result) && (
              <Button onClick={() => void review(row.id, null)}>Undo</Button>
            )}
        </section>
      ))}
    </>
  );
}
