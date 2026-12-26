import type { DeskReview } from '@/modules/desk/data';
import { ReviewPanel, detectorName, type ReviewFocus } from './review-panel';
import { SyncReceipt, type SyncSummary } from './sync-receipt';
import { Workflow as WorkflowIcon } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import { HoldingSources } from './holding-sources';
import { startWorkflow } from '@/modules/workflows/model';
import { useCallback, useEffect, useRef, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { CircleCheck, CircleDashed, Eye, Play, Upload } from 'lucide-react';
import type {
  BlindSpot,
  Citation,
  Finding,
  PersistedRun,
} from '@contracts/index';
import { TopBar } from '@/app/top-bar';
import { Button, Dialog, EmptyState, Panel, Tag } from '@/ui';
import {
  dismissFinding,
  importPortfolioWorkbook,
  runDetection,
  runPreflight,
  saveReportExport,
} from '@/lib/ipc';
import { extractPdfText } from '@/lib/pdf';
import { blindSpotsFromRun } from '@/lib/run';

interface Holding {
  id: string;
  name: string;
  ticker: string | null;
  cik?: string | null;
  lei?: string | null;
  form?: string | null;
  weight: string | null;
  filing: number | null;
  records: number;
  checks: Record<string, string>;
  matches: string[];
  confirmed: string[];
}
export interface Overview {
  companies: Holding[];
  checks: string[];
  findings: Finding[];
  runId: string | null;
  lastSweep: number | null;
  lists: number;
  staleLists?: string[];
  sync?: SyncSummary | null;
  blindSpots?: BlindSpot[];
  exported?: boolean;
  sample?: boolean;
}

function sweepTime(timestamp: number) {
  const date = new Date(timestamp * 1000);
  const today = new Date();
  const time = date.toLocaleTimeString('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
  });
  if (date.toDateString() === today.toDateString()) return time;
  return (
    date.toLocaleDateString('en-GB', {
      day: 'numeric',
      month: 'short',
      year: date.getFullYear() === today.getFullYear() ? undefined : 'numeric',
    }) +
    ' · ' +
    time
  );
}

export function Watchlist({
  initialReview,
  notices,
  onActivity,
  onRefresh,
  getSweepThread,
  openCompany,
  onExplain,
  onMatch,
}: {
  initialReview?: DeskReview;
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  getSweepThread: () => Promise<string>;
  openCompany: (id: string) => void;
  onMatch: (id: string) => void;
  onExplain: (id: string, citation?: Citation) => void;
}) {
  const [snapshot, setSnapshot] = useState<Overview>();
  const [review, setReview] = useState<ReviewFocus | undefined>(initialReview);
  const [upload, setUpload] = useState(false);
  const [receipt, showReceipt] = useState(false);
  const [identity, reviewIdentity] = useState<{
    holding: Holding;
    source?: 'sec_edgar' | 'gleif';
    code?: string;
  }>();
  const [issue, setIssue] = useState('');
  const [run, setRun] = useState<PersistedRun | null>(null);
  const [stage, setStage] = useState<number>();
  const [hidden, setHidden] = useState<string[]>([]);
  const revision = useRef(0);
  const reviewPanel = useRef<HTMLElement>(null);
  useEffect(() => {
    if (reviewPanel.current) reviewPanel.current.scrollTop = 0;
  }, [review]);
  const [addingFiles, showFiles] = useState(false);
  const refresh = useCallback(async () => {
    const request = ++revision.current;
    try {
      const data = await invoke<Overview>('watchlist_overview');
      if (request === revision.current) setSnapshot(data);
    } catch (e) {
      if (request === revision.current) setIssue(String(e));
    }
  }, []);
  useEffect(() => {
    void refresh();
    return () => {
      revision.current++;
    };
  }, [refresh]);

  const companies = snapshot?.companies ?? [];
  const checks = snapshot?.checks ?? [];
  const missing = companies.filter(c => !c.records);
  const findings =
    snapshot?.findings.filter(f => !hidden.includes(f.fingerprint)) ?? [];
  const spots = snapshot?.blindSpots ?? blindSpotsFromRun(run);
  const names = new Map(companies.map(c => [c.id, c.name]));
  const visibleSpots = spots.filter(
    s => s.detector !== 'sync/filings' || !missing.length,
  );
  const sweepId = snapshot?.runId;
  const sync = snapshot?.sync;
  const detected =
    snapshot?.findings.filter(f => f.lifecycle === 'new').length ?? 0;
  const gaps = sweepId ? spots.length : missing.length;
  const stages = [
    ['Preflight', gaps + (gaps === 1 ? ' blind spot' : ' blind spots')],
    [
      'Sync',
      sync
        ? sync.publicRequests +
          (sync.publicRequests === 1 ? ' public request' : ' public requests')
        : 'Cached evidence',
    ],
    ['Detect', detected + (detected === 1 ? ' new finding' : ' new findings')],
    ['Review', findings.length + ' open'],
    [
      'Export',
      snapshot?.exported ||
      run?.steps.some(s => s.kind === 'export' && s.status === 'completed')
        ? 'Saved'
        : 'Not started',
    ],
  ];

  async function sweep() {
    let unlisten: (() => void) | undefined;
    setIssue('');
    setStage(0);
    try {
      const prepared = await runPreflight(await getSweepThread());
      setRun(prepared);
      setStage(1);
      unlisten = await listen<string>('sweep-synced', event => {
        if (event.payload === prepared.id) setStage(2);
      }).catch(() => undefined);
      const reviewed = await runDetection(prepared.id);
      setStage(3);
      setRun(reviewed);
      setReview(undefined);
      setHidden([]);
      await refresh();
      onRefresh();
    } catch (e) {
      setIssue(String(e));
    } finally {
      unlisten?.();
      setStage(undefined);
    }
  }

  async function exportReport() {
    if (!sweepId) return;
    setStage(4);
    try {
      const saved = await saveReportExport(sweepId, 'Watchlist sweep');
      if (saved) {
        setIssue('Report saved.');
        await refresh();
        onRefresh();
      }
    } catch (e) {
      setIssue(String(e));
    } finally {
      setStage(undefined);
    }
  }

  return (
    <>
      <TopBar
        title="Watchlist"
        notices={notices}
        onActivity={onActivity}
        meta={
          companies.length +
          (companies.length === 1 ? ' company' : ' companies') +
          (snapshot?.lastSweep
            ? ' · Last sweep ' + sweepTime(snapshot.lastSweep)
            : '')
        }
        menuLabel="Sweep actions"
        titleMenu={
          <Button
            variant="ghost"
            onClick={() => startWorkflow('Weekly watchlist sweep')}
          >
            <WorkflowIcon /> Make this a workflow
          </Button>
        }
      >
        <Button disabled={stage != null} onClick={() => setUpload(true)}>
          <Upload />
          Import holdings
        </Button>
        <Button
          variant="primary"
          disabled={!companies.length || stage != null}
          onClick={() => void sweep()}
        >
          <Play />
          {stage != null && stage !== 4 ? 'Running…' : 'Run sweep'}
        </Button>
      </TopBar>
      <ol className="sweep-stages" aria-label="Sweep progress">
        {stages.map(([title, detail], index) => {
          const done =
            stage === undefined
              ? Boolean(sweepId && index < 3) || detail === 'Saved'
              : index < stage;
          const active = index === (stage ?? (sweepId ? 3 : 0));
          const Icon = done ? CircleCheck : CircleDashed;
          return (
            <li
              key={title}
              data-state={done ? 'done' : active ? 'active' : 'pending'}
            >
              <Icon />
              <div>
                {index === 1 && sync && stage === undefined ? (
                  <button
                    title="View saved source results"
                    aria-haspopup="dialog"
                    onClick={() => showReceipt(true)}
                  >
                    Sync
                  </button>
                ) : index === 4 ? (
                  <button
                    disabled={!sweepId || stage != null}
                    onClick={() => void exportReport()}
                  >
                    Export
                  </button>
                ) : (
                  title
                )}
                <small>{stage === index ? 'In progress' : detail}</small>
              </div>
            </li>
          );
        })}
      </ol>
      {issue && (
        <p className="table-note" role="status">
          {issue}
        </p>
      )}
      <div className="split-view watch-page">
        <section>
          {companies.length ? (
            <table className="record-table holdings">
              <colgroup>
                <col />
                <col style={{ width: 64 }} />
                <col style={{ width: 120 }} />
                <col style={{ width: 140 }} />
                <col style={{ width: 166 }} />
                <col style={{ width: 88 }} />
              </colgroup>
              <thead>
                <tr>
                  {[
                    'Company',
                    'Weight',
                    'Last filing',
                    'Checks',
                    'Open flags',
                    'Sanctions',
                  ].map(h => (
                    <th key={h}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {companies.map(c => {
                  const flags = findings.filter(f => f.entities.includes(c.id));
                  const ran = checks.filter(
                    k => c.checks[k] && c.checks[k] !== 'not_checked',
                  );
                  const filing = c.filing
                    ? c.records
                      ? [
                          c.form,
                          new Date(c.filing * 1000).toLocaleDateString(
                            'en-GB',
                            {
                              day: 'numeric',
                              month: 'short',
                              timeZone: c.form ? 'UTC' : undefined,
                            },
                          ),
                        ]
                          .filter(Boolean)
                          .join(' · ')
                      : 'PDF only'
                    : '—';
                  return (
                    <tr key={c.id} onClick={() => openCompany(c.id)}>
                      <td>
                        <button type="button" title={c.name}>
                          <code>{c.ticker || '—'}</code>
                          {c.name}
                        </button>
                      </td>
                      <td>
                        <code>{c.weight ? c.weight + '%' : '—'}</code>
                      </td>
                      <td data-pdf={filing === 'PDF only'}>
                        {snapshot?.sample ? (
                          filing
                        ) : (
                          <button
                            type="button"
                            className="holding-filing"
                            disabled={stage != null}
                            aria-label={'Review public sources for ' + c.name}
                            title="Review SEC and GLEIF records"
                            onClick={event => {
                              event.stopPropagation();
                              reviewIdentity({ holding: c });
                            }}
                          >
                            {filing === '—' ? 'Link source' : filing}
                          </button>
                        )}
                      </td>
                      <td>
                        <div
                          className="check-marks"
                          aria-label={ran.length + ' checks run'}
                        >
                          {checks.map(key => (
                            <i
                              key={key}
                              data-result={c.checks[key]}
                              title={
                                key.replaceAll('_', ' ') +
                                ' · ' +
                                (c.checks[key] ?? 'Not checked')
                              }
                            />
                          ))}
                          <code>
                            {ran.length}/{checks.length}
                          </code>
                        </div>
                      </td>
                      <td>
                        {flags.length ? (
                          <button
                            type="button"
                            className="holding-flag"
                            aria-label={'Review flags for ' + c.name}
                            onClick={event => {
                              event.stopPropagation();
                              if (sweepId)
                                setReview({
                                  runId: sweepId,
                                  findingId: flags[0].id,
                                  at: snapshot?.lastSweep ?? 0,
                                  holding: { id: c.id, name: c.name },
                                });
                            }}
                          >
                            <Tag outline title={flags[0].headline}>
                              {detectorName(flags[0].detector)}
                            </Tag>
                            {flags.length > 1 && (
                              <Tag outline>+{flags.length - 1}</Tag>
                            )}
                          </button>
                        ) : (
                          'None'
                        )}
                      </td>
                      <td
                        title={
                          c.matches.length
                            ? 'Possible name matches · ' + c.matches.join(', ')
                            : snapshot?.staleLists?.length
                              ? 'Out of date · ' +
                                snapshot.staleLists
                                  .map(id => (id === 'ofac' ? 'OFAC' : 'UN'))
                                  .join(', ')
                              : 'Exact name check against cached OFAC and UN lists'
                        }
                      >
                        {c.confirmed?.length || c.matches.length ? (
                          <button
                            className="watch-warning"
                            onClick={event => {
                              event.stopPropagation();
                              onMatch(c.id);
                            }}
                          >
                            {c.confirmed?.length
                              ? c.confirmed.length + ' confirmed'
                              : c.matches.length + ' possible'}
                          </button>
                        ) : snapshot?.staleLists?.length ? (
                          <span className="watch-warning">Out of date</span>
                        ) : snapshot?.lists === 2 ? (
                          'No match'
                        ) : snapshot?.lists ? (
                          'Partial'
                        ) : (
                          'Not checked'
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : (
            snapshot && (
              <EmptyState
                title="No companies on your watchlist"
                detail="Import your holdings to run a sweep."
                action={
                  <Button onClick={() => setUpload(true)}>
                    Import holdings
                  </Button>
                }
              />
            )
          )}
          {(!!missing.length || !!spots.length) && (
            <div className="table-note blind-strip">
              <Eye />
              <div>
                {missing.length > 0 && (
                  <p>
                    Blind spots · Missing machine-readable filings for{' '}
                    {missing.map(c => c.name).join(', ')}.
                  </p>
                )}
                {visibleSpots.length > 0 && (
                  <details>
                    <summary>
                      {visibleSpots.length}{' '}
                      {visibleSpots.length === 1
                        ? 'more blind spot'
                        : 'more blind spots'}
                    </summary>
                    {visibleSpots.map((s, i) => (
                      <p key={i}>
                        {s.detector.startsWith('sync/') && (
                          <strong>
                            {s.detector.slice(5).replaceAll('_', ' ')} ·{' '}
                          </strong>
                        )}
                        {s.reason}
                        {!!s.affected_entities.length &&
                          ' · ' +
                            s.affected_entities
                              .map(id => names.get(id) ?? id)
                              .join(', ')}
                      </p>
                    ))}
                  </details>
                )}
              </div>
              <Button
                disabled={stage != null || !companies.length}
                onClick={() => showFiles(true)}
              >
                <Upload />
                Import PDFs
              </Button>
            </div>
          )}
        </section>
        <aside
          ref={reviewPanel}
          className="watch-findings"
          aria-label="Sweep findings"
        >
          {snapshot ? (
            <ReviewPanel
              findings={findings}
              labelFor={finding => {
                const company = companies.find(item =>
                  finding.entities.includes(item.id),
                );
                return company?.ticker || company?.name;
              }}
              runId={snapshot.runId}
              target={review}
              onLatest={() => setReview(undefined)}
              onExplain={onExplain}
              onDismiss={async (finding, reason) => {
                if (!sweepId)
                  throw new Error('The sweep is no longer available.');
                await dismissFinding(sweepId, finding.fingerprint, reason);
                setHidden(existing => [...existing, finding.fingerprint]);
                setReview(current =>
                  current?.findingId === finding.id ? undefined : current,
                );
                onRefresh();
              }}
            />
          ) : (
            !issue && (
              <p className="table-note" role="status">
                Opening findings…
              </p>
            )
          )}
        </aside>
      </div>
      {addingFiles && (
        <FilingImport
          companies={companies}
          close={() => showFiles(false)}
          finish={message => {
            showFiles(false);
            setIssue(message);
            onRefresh();
            void refresh();
          }}
        />
      )}
      {receipt && sync && (
        <SyncReceipt
          receipt={sync}
          names={names}
          close={() => showReceipt(false)}
          review={
            snapshot?.sample
              ? undefined
              : (id, source, code) => {
                  const holding = companies.find(c => c.id === id);
                  if (holding) {
                    showReceipt(false);
                    reviewIdentity({ holding, source, code });
                  }
                }
          }
        />
      )}
      {identity && (
        <HoldingSources
          holding={identity.holding}
          initialSource={identity.source}
          initialCode={identity.code}
          close={() => reviewIdentity(undefined)}
          linked={() => {
            reviewIdentity(undefined);
            setIssue('Public record linked. Run a sweep to update checks.');
            void refresh();
            onRefresh();
          }}
        />
      )}
      {upload && (
        <HoldingsDialog
          onClose={() => setUpload(false)}
          onDone={() => {
            setUpload(false);
            onRefresh();
            void refresh();
          }}
        />
      )}
    </>
  );
}

function FilingImport({
  companies,
  close,
  finish,
}: {
  companies: Holding[];
  close: () => void;
  finish: (result: string) => void;
}) {
  const missing = companies.filter(c => !c.records);
  const [issuer, select] = useState(missing.length === 1 ? missing[0].id : '');
  const [files, choose] = useState<File[]>([]);
  const [busy, setBusy] = useState(false);
  const company = companies.find(c => c.id === issuer);
  async function add() {
    if (!company || !files.length || busy) return;
    setBusy(true);
    try {
      await importPdfs(files, company.id);
      finish(
        'Saved ' +
          files.length +
          (files.length === 1 ? ' PDF' : ' PDFs') +
          ' for ' +
          company.name +
          '. Run a sweep to update checks.',
      );
    } catch (e) {
      finish(String(e));
    }
  }
  return (
    <Dialog
      title="Import PDFs"
      busy={busy}
      onClose={() => {
        if (!busy) close();
      }}
    >
      <Panel.Body>
        <div className="holdings-form">
          <label>
            Company
            <select
              value={issuer}
              disabled={busy}
              onChange={e => select(e.target.value)}
            >
              <option value="">Choose a company</option>
              {companies.map(c => (
                <option key={c.id} value={c.id}>
                  {c.name}
                  {!c.records ? ' · Missing filings' : ''}
                </option>
              ))}
            </select>
          </label>
          <label>
            Choose filings for this company
            <input
              type="file"
              accept=".pdf"
              multiple
              disabled={busy}
              onChange={e => choose([...(e.target.files ?? [])])}
            />
          </label>
          <p>
            All selected PDFs will be linked to this company, including
            unassigned copies in the Library. Files linked to other companies
            keep their existing links.
          </p>
          <Button
            variant="primary"
            disabled={busy || !company || !files.length}
            onClick={() => void add()}
          >
            {busy ? 'Adding…' : 'Import PDFs'}
          </Button>
        </div>
      </Panel.Body>
    </Dialog>
  );
}

export async function importPdfs(files: File[], issuer: string) {
  const errors: string[] = [];
  for (const file of files) {
    try {
      if (file.size > 100 * 1024 * 1024)
        throw new Error('Select a PDF no larger than 100 MB.');
      const bytes = new Uint8Array(await file.arrayBuffer());
      const { pageCount, chunks } = await extractPdfText(bytes);
      await invoke('shelf_import', {
        name: file.name,
        bytes: Array.from(bytes),
        pageCount,
        chunks,
        company: issuer,
        assignUnlinked: true,
      });
    } catch (e) {
      errors.push(file.name + ' · ' + String(e));
    }
  }
  if (errors.length)
    throw new Error(
      files.length -
        errors.length +
        ' of ' +
        files.length +
        ' saved. ' +
        errors.join(' · '),
    );
}

function HoldingsDialog({
  onClose,
  onDone,
}: {
  onClose: () => void;
  onDone: () => void;
}) {
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  async function save(file?: File) {
    setBusy(true);
    try {
      if (file)
        await importPortfolioWorkbook(
          file.name,
          Array.from(new Uint8Array(await file.arrayBuffer())),
        );
      else {
        const rows = input
          .trim()
          .split(/\r?\n/)
          .filter(line => line.trim())
          .map(line => line.split('\t').map(value => value.trim()));
        const headings = rows[0]?.map(h => h.toLowerCase()) ?? [];
        const company = headings.findIndex(h =>
          ['company', 'company name', 'entity', 'name'].includes(h),
        );
        const ticker =
          company < 0
            ? 1
            : headings.findIndex(h => ['symbol', 'ticker'].includes(h));
        const weight =
          company < 0 ? 2 : headings.findIndex(h => h.startsWith('weight'));
        await invoke('import_holdings', {
          rows: rows
            .slice(company < 0 ? 0 : 1)
            .map(row => [
              row[Math.max(company, 0)] ?? '',
              row[ticker] ?? '',
              row[weight] ?? '',
            ]),
        });
      }
      onDone();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <Dialog title="Import holdings" onClose={onClose}>
      <Panel.Body>
        <div className="holdings-form">
          <label>
            Choose an Excel workbook with a Company column
            <input
              type="file"
              accept=".xlsx"
              disabled={busy}
              onChange={event => {
                const file = event.target.files?.[0];
                if (file) void save(file);
              }}
            />
          </label>
          <label>
            Or enter one company per line. You can paste a table with Company,
            Ticker and Weight columns.
            <textarea
              rows={6}
              value={input}
              placeholder="Company name"
              onChange={event => setInput(event.target.value)}
            />
          </label>
          {error && <p role="alert">{error}</p>}
          <Button
            variant="primary"
            disabled={busy || !input.trim()}
            onClick={() => void save()}
          >
            Import companies
          </Button>
        </div>
      </Panel.Body>
    </Dialog>
  );
}
