import type { ThreadSummary } from '@contracts/index';
import { desktop as invoke } from '@/lib/ipc';
import { useEffect, useRef, useState } from 'react';
import {
  Check,
  CircleAlert,
  CircleCheck,
  Download,
  Info,
  ListChecks,
  MessagesSquare,
  X,
} from 'lucide-react';
import type { OpenDocument } from '@/modules/library/reader-target';
import { amount } from './explain';
import { TopBar } from '@/app/top-bar';
import {
  Button,
  EmptyState,
  IconButton,
  SegmentedControl,
  VerdictChip,
} from '@/ui';

export type Assessment =
  | 'supported'
  | 'disputed'
  | 'contradicted'
  | 'unverified';
interface Source {
  id: string;
  documentId: string;
  page: number;
  source: string;
  value: string;
  unit: string | null;
  scale: number | null;
  basis: string | null;
  currency: string | null;
}
export interface Claim {
  id: string;
  entityId: string;
  company: string;
  ticker: string | null;
  period: string;
  modelId: string;
  measure?: string;
  title: string;
  statement: Source;
  filing: Source | null;
  conflictingFiling?: Source | null;
  verdict: Assessment;
  gap: string | null;
  cause: string | null;
  reading: string | null;
  tracked: boolean;
  fingerprint: string;
  checks: Array<{ title: string; verdict: string; reason: string | null }>;
  decisions: Array<{
    assessment: string;
    author: string;
    note: string;
    at: number;
    current: boolean;
  }>;
}
export interface Ledger {
  items: Claim[];
  checkCount: number;
}
const categories = [
  'Needs review',
  'Disputed',
  'Contradicted',
  'Supported',
  'All',
] as const;
type Category = (typeof categories)[number];

function matches(row: Claim, category: Category) {
  if (category === 'All') return true;
  if (category === 'Needs review')
    return row.verdict !== 'supported' && !row.decisions.some(d => d.current);
  return row.verdict === category.toLowerCase();
}

export function reviewClaim({
  id,
  fingerprint,
}: Pick<Claim, 'id' | 'fingerprint'>) {
  return invoke<ThreadSummary>('review_claim_in_thread', { id, fingerprint });
}

export function useLedger(entity?: string) {
  const [ledger, setLedger] = useState<Ledger>();
  const [error, setError] = useState('');
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let active = true;
    void invoke<Ledger>('claims_list', { filter: entity ?? null })
      .then(value => {
        if (active) {
          setLedger(value);
          setError('');
        }
      })
      .catch(reason => {
        if (active) setError(String(reason));
      });
    return () => {
      active = false;
    };
  }, [entity, revision]);
  return { ledger, error, refresh: () => setRevision(n => n + 1) };
}

export function Claims({
  initialClaim,
  openDocument,
  entity,
  notices,
  onActivity,
  onRefresh,
  onThread,
  onPlan,
  onExplain,
  embedded,
}: {
  initialClaim?: string;
  openDocument?: OpenDocument;
  entity?: string;
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  onThread?: (thread: ThreadSummary) => void;
  onPlan: (question: string) => Promise<void>;
  onExplain: (id: string) => void;
  embedded?: boolean;
}) {
  const { ledger, error, refresh } = useLedger(entity);
  const [filter, setFilter] = useState<Category>(
    embedded || initialClaim ? 'All' : 'Needs review',
  );
  const [company, setCompany] = useState('');
  const [source, setSource] = useState('');
  const [selected, setSelected] = useState<string | null | undefined>(
    initialClaim,
  );
  const initialRow = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    if (initialClaim && ledger && initialRow.current) {
      initialRow.current.scrollIntoView?.({ block: 'nearest' });
    }
  }, [initialClaim, !!ledger]);
  const [detail, setDetail] = useState<Claim>();
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState('');
  const rows = ledger?.items ?? [];
  const scoped = rows.filter(
    row =>
      (!company || row.entityId === company) &&
      (!source || row.statement.source === source),
  );
  const visible = scoped.filter(row => matches(row, filter));
  const active =
    selected === null
      ? undefined
      : (visible.find(row => row.id === selected) ??
        (selected && selected === initialClaim ? undefined : visible[0]));
  const current =
    detail &&
    detail.id === active?.id &&
    detail.fingerprint === active.fingerprint
      ? detail
      : active;
  const needsReview = scoped.filter(row => matches(row, 'Needs review')).length;
  const companies = new Map(rows.map(row => [row.entityId, row.company]));
  const sources = new Set(rows.map(row => row.statement.source));

  useEffect(() => {
    if (!active) return;
    let live = true;
    void invoke<Claim>('claim_detail', { id: active.id })
      .then(value => {
        if (live) setDetail(value);
      })
      .catch(reason => {
        if (live) setNotice(String(reason));
      });
    return () => {
      live = false;
    };
  }, [active, ledger]);

  async function act(run: () => Promise<void>) {
    setBusy(true);
    setNotice('');
    try {
      await run();
    } catch (reason) {
      setNotice(String(reason));
    } finally {
      setBusy(false);
    }
  }
  const actions = (
    <>
      <Button
        disabled={busy}
        onClick={() =>
          void act(async () => {
            await invoke('run_ledger_checks');
            refresh();
            onRefresh();
            setNotice('Checks complete.');
          })
        }
      >
        <ListChecks />
        Run checks
      </Button>
      <Button
        disabled={busy || !visible.length}
        onClick={() =>
          void act(async () => {
            const saved = await invoke<boolean>('export_claims', {
              ids: visible.map(row => row.id),
            });
            if (saved) setNotice('Claim records exported.');
          })
        }
      >
        <Download />
        Export
      </Button>
    </>
  );
  return (
    <>
      {!embedded && (
        <TopBar
          title="Claims"
          meta={rows.length + ' claims · ' + needsReview + ' need review'}
          onActivity={onActivity}
          notices={notices}
        >
          {actions}
        </TopBar>
      )}
      <div className="ledger-page split-view">
        <section className="ledger-main">
          {ledger && initialClaim && selected === initialClaim && !active && (
            <p role="status" className="table-note">
              This tracked claim is no longer available. Select another claim to
              review.
            </p>
          )}
          <div className="ledger-tools">
            <SegmentedControl<Category>
              label="Claim verdict"
              value={filter}
              options={categories.map(value => ({
                value,
                label:
                  value +
                  (value === 'All'
                    ? ''
                    : ' ' + scoped.filter(row => matches(row, value)).length),
              }))}
              onChange={value => {
                setFilter(value);
                setSelected(undefined);
              }}
            />
            <div>
              {!entity && (
                <select
                  aria-label="Company"
                  value={company}
                  onChange={event => {
                    setCompany(event.target.value);
                    setSelected(undefined);
                  }}
                >
                  <option value="">Company</option>
                  {[...companies].map(([id, name]) => (
                    <option key={id} value={id}>
                      {name}
                    </option>
                  ))}
                </select>
              )}
              <select
                aria-label="Said in"
                value={source}
                onChange={event => {
                  setSource(event.target.value);
                  setSelected(undefined);
                }}
              >
                <option value="">Said in</option>
                {[...sources].map(name => (
                  <option key={name}>{name}</option>
                ))}
              </select>
            </div>
          </div>
          {(error || notice) && (
            <p className="table-note" role="status">
              {error || notice}
            </p>
          )}
          {!ledger && !error && (
            <p className="table-note">Opening local records…</p>
          )}
          {visible.length > 0 && (
            <table className="ledger-table record-table">
              <colgroup>
                <col />
                <col style={{ width: 80 }} />
                <col style={{ width: 128 }} />
                <col style={{ width: 120 }} />
                <col style={{ width: 124 }} />
              </colgroup>
              <thead>
                <tr>
                  {['Claim', 'Company', 'Said in', 'Verdict', 'Gap'].map(
                    name => (
                      <th key={name}>{name}</th>
                    ),
                  )}
                </tr>
              </thead>
              <tbody>
                {visible.map(row => (
                  <tr
                    key={row.id}
                    ref={row.id === initialClaim ? initialRow : undefined}
                    aria-selected={active?.id === row.id}
                    onClick={() => setSelected(row.id)}
                  >
                    <td>
                      <button type="button" title={row.title} dir="auto">
                        {row.title}
                      </button>
                    </td>
                    <td title={row.company}>
                      <code>{row.ticker || row.company}</code>
                    </td>
                    <td title={row.statement.source}>{row.statement.source}</td>
                    <td>
                      <VerdictChip tone={row.verdict}>
                        {row.tracked ? 'Tracked' : undefined}
                      </VerdictChip>
                    </td>
                    <td title={row.gap || undefined}>
                      <code>{row.gap || '—'}</code>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {ledger && !visible.length && (
            <EmptyState
              title={rows.length ? 'No claims in this view' : 'No claims yet'}
              detail={
                rows.length
                  ? 'Change the filter to see other records.'
                  : 'Import a filing or a workbook to review its figures.'
              }
              action={
                rows.length > 0 && (
                  <Button
                    onClick={() => {
                      setFilter('All');
                      setCompany('');
                      setSource('');
                    }}
                  >
                    Show all claims
                  </Button>
                )
              }
            />
          )}
          {ledger && (
            <footer className="table-note">
              <Info />
              Verdicts come from {ledger.checkCount} fixed checks. A model may
              read text, but it never supplies a number.
            </footer>
          )}
        </section>
        {current && (
          <ClaimPanel
            openDocument={openDocument}
            key={current.id + '/' + current.fingerprint}
            claim={current}
            busy={busy}
            onClose={() => setSelected(null)}
            onReview={
              onThread
                ? () =>
                    void act(async () => {
                      const thread = await reviewClaim(current);
                      onThread(thread);
                    })
                : undefined
            }
            onPlan={question =>
              void act(async () => {
                await onPlan(question);
                setNotice('Added to call plan.');
              })
            }
            onExplain={onExplain}
            onSave={(verdict, note) =>
              void act(async () => {
                const record = await invoke<Claim>('claim_decide', {
                  id: current.id,
                  fingerprint: current.fingerprint,
                  verdict,
                  note,
                });
                setDetail(record);
                refresh();
                onRefresh();
                setNotice('Decision saved to the local audit trail.');
              })
            }
          />
        )}
      </div>
    </>
  );
}

function ClaimPanel({
  openDocument,
  claim,
  busy,
  onSave,
  onReview,
  onPlan,
  onClose,
  onExplain,
}: {
  openDocument?: OpenDocument;
  claim: Claim;
  busy: boolean;
  onClose: () => void;
  onPlan: (question: string) => void;
  onReview?: () => void;
  onSave: (verdict: string, note: string) => void;
  onExplain: (id: string) => void;
}) {
  const [decision, choose] = useState('');
  const [note, setNote] = useState('');
  const filed = claim.filing;
  const conflict = claim.conflictingFiling;
  const assertion = claim.statement.id.startsWith('assertion/');
  const missing = conflict
    ? 'A public explanation for the difference between these figures.'
    : !filed || claim.tracked || claim.verdict === 'unverified'
      ? claim.gap || 'A comparable filing is missing.'
      : claim.cause
        ? 'Evidence that reconciles the stated cause with the filing.'
        : null;
  return (
    <aside className="claim-panel" aria-label="Claim detail">
      <header>
        <VerdictChip tone={claim.verdict}>
          {claim.tracked ? 'Tracked' : undefined}
        </VerdictChip>
        <code>
          {claim.ticker || claim.company} · {claim.period}
        </code>
        {onReview && (
          <IconButton
            label="Review in a thread"
            disabled={busy}
            onClick={onReview}
          >
            <MessagesSquare />
          </IconButton>
        )}
        <IconButton label="Close detail" onClick={onClose}>
          <X />
        </IconButton>
      </header>
      <h2 dir="auto">{claim.title}</h2>
      <div className="cause-chain">
        <Statement
          title="The claim"
          text={measurement(claim, claim.statement)}
          kind={assertion ? 'Company statement' : 'Source figure'}
          source={claim.statement}
          quote={assertion ? claim.title : undefined}
          openDocument={openDocument}
          onExplain={() => onExplain(claim.statement.id.replace(/^fact\//, ''))}
        />
        {filed && (
          <Statement
            title="What the filing shows"
            text={measurement(claim, filed)}
            kind="Filed figure"
            source={filed}
            openDocument={openDocument}
            onExplain={() => onExplain(filed.id)}
          />
        )}
        {conflict && (
          <Statement
            title="Conflicting record"
            text={measurement(claim, conflict)}
            kind="Filed figure"
            source={conflict}
            openDocument={openDocument}
            onExplain={() => onExplain(conflict.id)}
          />
        )}
        {claim.cause && (
          <Statement
            title="Caused by"
            text={claim.cause}
            kind="Note on the claim"
            source={claim.statement}
            quote={claim.title}
            openDocument={openDocument}
          />
        )}
        {claim.reading && (
          <Statement
            title="Reading"
            text={claim.reading}
            kind="Model reading"
          />
        )}
        {missing && (
          <div className="chain-step missing">
            <span className="type-mono-meta">Not in what we have</span>
            <p>{missing}</p>
            <button
              className="text-action"
              disabled={busy}
              onClick={() =>
                onPlan(
                  conflict
                    ? 'Which public disclosure reconciles the figures for ' +
                        claim.company +
                        '’s ' +
                        (claim.measure || claim.modelId.replaceAll('_', ' ')) +
                        ' in ' +
                        claim.period +
                        '?'
                    : claim.cause
                      ? 'What evidence supports the explanation given for “' +
                        claim.title +
                        '”?'
                      : 'Can you provide supporting evidence for “' +
                        claim.title +
                        '”?',
                )
              }
            >
              Add to call plan
            </button>
          </div>
        )}
      </div>
      <div className="claim-checks">
        <strong>Checks run</strong>
        {claim.checks.map((check, i) => (
          <div
            key={i}
            data-result={check.verdict}
            title={check.reason ?? undefined}
          >
            {check.verdict === 'Pass' ? <CircleCheck /> : <CircleAlert />}
            <span>{check.title}</span>
            <code>{check.verdict}</code>
          </div>
        ))}
      </div>
      {claim.decisions.length > 0 && (
        <details className="claim-history">
          <summary>Audit trail · {claim.decisions.length}</summary>
          {claim.decisions.map((row, i) => (
            <section key={i}>
              <strong>
                {row.assessment}
                {!row.current && ' · Earlier evidence'}
              </strong>
              <p>{row.note}</p>
              <small>
                {row.author} · {new Date(row.at * 1000).toLocaleString()}
              </small>
            </section>
          ))}
        </details>
      )}
      <div className="claim-decide">
        {decision ? (
          <form
            onSubmit={event => {
              event.preventDefault();
              onSave(decision, note);
            }}
          >
            <label>
              Decision
              <select
                value={decision}
                onChange={event => choose(event.target.value)}
              >
                {[
                  'supported',
                  'disputed',
                  'contradicted',
                  'unverified',
                  'dismissed',
                ].map(value => (
                  <option key={value}>{value}</option>
                ))}
              </select>
            </label>
            <textarea
              aria-label="Decision note"
              placeholder="Why did you make this decision?"
              value={note}
              onChange={event => setNote(event.target.value)}
            />
            <Button
              type="submit"
              variant="primary"
              disabled={busy || !note.trim()}
            >
              Save decision
            </Button>
            <Button variant="ghost" onClick={() => choose('')}>
              Cancel
            </Button>
          </form>
        ) : (
          <>
            <p>
              Your decision is logged with the time and kept in the audit trail.
            </p>
            <div>
              <Button variant="primary" onClick={() => choose(claim.verdict)}>
                <Check />
                Confirm {claim.verdict}
              </Button>
              <Button
                onClick={() =>
                  choose(
                    claim.verdict === 'supported' ? 'disputed' : 'supported',
                  )
                }
              >
                {claim.verdict === 'supported' ? 'Dispute' : 'Mark supported'}
              </Button>
              <Button variant="ghost" onClick={() => choose('dismissed')}>
                Dismiss
              </Button>
            </div>
          </>
        )}
      </div>
    </aside>
  );
}

function measurement(claim: Claim, source: Source) {
  const value = amount({ ...source, unit: source.unit || source.currency });
  return [claim.measure, value, claim.period].filter(Boolean).join(' · ');
}

function Statement({
  openDocument,
  title,
  text,
  quote,
  source,
  kind,
  onExplain,
}: {
  title: string;
  text: string;
  quote?: string;
  openDocument?: OpenDocument;
  source?: Source;
  kind:
    | 'Company statement'
    | 'Source figure'
    | 'Filed figure'
    | 'Note on the claim'
    | 'Model reading';
  onExplain?: () => void;
}) {
  const label = source?.source.split(/[\\/]/).at(-1);
  const body = (
    <>
      <span className="type-mono-meta">{title}</span>
      <p dir="auto">{text}</p>
      <small>
        {[kind, label, source && source.page > 0 && 'page ' + source.page]
          .filter(Boolean)
          .join(' · ')}
      </small>
    </>
  );
  if (!source)
    return (
      <div className="chain-step" data-kind={kind}>
        {body}
      </div>
    );
  const record = source.id.replace(/^(?:fact|assertion)\//, '');
  return (
    <details className="chain-step" data-kind={kind}>
      <summary>{body}</summary>
      <div className="claim-source">
        {quote && <blockquote dir="auto">“{quote}”</blockquote>}
        <strong dir="auto">{source.source}</strong>
        <code>
          {[
            source.value,
            source.scale ? '× 10^' + source.scale : null,
            source.unit || source.currency,
            source.basis,
          ]
            .filter(Boolean)
            .join(' ')}
        </code>
        {openDocument && (
          <button
            className="text-action"
            type="button"
            onClick={() =>
              openDocument(
                source.documentId,
                source.page > 0 ? source.page : undefined,
                record,
                { text: quote, figure: source.value },
              )
            }
          >
            {source.documentId.startsWith('reference-document:')
              ? 'Open saved record'
              : source.page > 0
                ? 'Open page ' + source.page
                : 'Open document'}
          </button>
        )}
        {onExplain && (
          <button type="button" className="text-action" onClick={onExplain}>
            Explain this number
          </button>
        )}
      </div>
    </details>
  );
}
