import type { OpenDocument } from '@/modules/library/reader-target';
import {
  comparePeriods,
  dimension,
  numeric,
  seriesFor,
  periodCount,
  peerContext,
} from './series';
import type { Freshness } from '@/modules/desk/data';
import { desktop as invoke } from '@/lib/ipc';
import { ArrowRight, Plus, Upload } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import {
  CartesianGrid,
  Line,
  LineChart,
  ReferenceDot,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { TopBar } from '@/app/top-bar';
import { Button, EmptyState, SegmentedControl, Tag, VerdictChip } from '@/ui';
import { Claims, useLedger, type Claim } from '@/modules/claims/claims';
import { NumberCard, amount, type Figure } from '@/modules/claims/explain';
import { importPdfs } from '@/modules/watchlist/watchlist';

interface Filing {
  id: string;
  name: string;
  at: number | null;
  period: string | null;
  pages: number | null;
  filing?: boolean;
}
interface Diff {
  section: string;
  kind: string;
  before: string | null;
  after: string | null;
  beforePages?: number[];
  afterPages?: number[];
}
interface CompanyCall {
  id: string;
  title: string;
  kind: 'listen' | 'agent' | 'copilot';
  status: string;
  at: number;
  transcript: boolean;
}
export interface Profile {
  id: string;
  name: string;
  ticker: string | null;
  exchange?: string | null;
  figures: Figure[];
  documents: Filing[];
  calls: CompanyCall[];
  annual: Record<string, string>;
  changes: Diff[];
  skippedPages?: number[];
}
const tabs = [
  'Overview',
  'Statements',
  'Filing diff',
  'Forensics',
  'Claims',
  'Calls',
  'Documents',
] as const;
const preferred = [
  'revenue',
  'gross_margin',
  'net_debt_to_ebitda',
  'free_cash_flow',
  'net_income',
  'operating_cash_flow',
];
const rank = (f: Figure) => {
  const i = preferred.indexOf(f.model.split('.').at(-1) ?? '');
  return i < 0 ? preferred.length : i;
};

const date = (at?: number | null) =>
  at
    ? new Date(at * 1000).toLocaleDateString('en-GB', {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
      })
    : 'No date';
// Keep the filed decimal text intact. Abbreviate only known display units.
function tileAmount(f: Figure) {
  if (f.unit === '%' && !f.scale) return amount(f);
  if ((f.unit === 'x' || f.unit === '×') && !f.scale) return f.value + 'x';
  const currency = f.unit?.toUpperCase();
  if (!currency || !['USD', 'EUR', 'GBP'].includes(currency)) return amount(f);
  const suffix = new Map([
    [0, ''],
    [3, 'K'],
    [6, 'M'],
    [9, 'B'],
    [12, 'T'],
  ]).get(f.scale ?? 0);
  if (suffix === undefined) return amount(f);
  const symbol = currency === 'USD' ? '$' : currency === 'EUR' ? '€' : '£';
  const value = amount({ ...f, unit: null, scale: null });
  return (
    (value.startsWith('-') ? '−' : '') +
    symbol +
    value.replace(/^-/, '') +
    suffix
  );
}
export function CompanyPage({
  id,
  freshness,
  notices,
  onActivity,
  onRefresh,
  onPlan,
  onExplain,
  openCompany,
  openDocument,
  openCall,
  planCall,
  onAsk,
}: {
  id: string;
  freshness?: Freshness;
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  onPlan: (question: string) => Promise<void>;
  onExplain: (id: string) => void;
  openCompany: (id: string) => void;
  openDocument: OpenDocument;
  openCall: (id: string) => void;
  planCall: () => void;
  onAsk: (name: string) => void;
}) {
  const [data, setData] = useState<Profile>();
  const [error, setError] = useState('');
  const [revision, setRevision] = useState(0);
  const [tab, setTab] = useState<(typeof tabs)[number]>('Overview');
  const [period, setPeriod] = useState('');
  const [currency, setCurrency] = useState('');
  const [view, setView] = useState<'Chart' | 'Table'>('Chart');
  const [metric, setMetric] = useState('');
  const [explained, explain] = useState<string | null>();
  const [peers, setPeers] = useState('all');
  const picker = useRef<HTMLInputElement>(null);
  const { ledger, refresh } = useLedger(id);
  const claims = ledger?.items ?? [];
  useEffect(() => {
    let live = true;
    void invoke<Profile>('company_profile', { id })
      .then(value => {
        if (live) {
          setData(value);
          setError('');
        }
      })
      .catch(e => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [revision, id]);

  const all = data?.figures ?? [];
  const mine = all.filter(f => f.company === id);
  const currencies = [...new Set(mine.map(f => f.currency))];
  const unit = currency || currencies[0];
  const facts = mine.filter(f => f.currency === unit);
  const periods = [...new Set(facts.map(f => f.period))].sort((a, b) =>
    comparePeriods(b, a),
  );
  const asOf = periods.includes(period) ? period : periods[0];
  const current = facts
    .filter(f => f.period === asOf && numeric(f))
    .sort((a, b) => rank(a) - rank(b));
  const unique = new Map<string, Figure | null>();
  for (const f of current) {
    const key = dimension(f);
    unique.set(key, unique.has(key) ? null : f);
  }
  const tiles = [...unique.values()]
    .filter((f): f is Figure => !!f)
    .slice(0, 4);
  const selected =
    tiles.find(f => dimension(f) === metric) ??
    tiles.find(f => f.model === 'computed.gross_margin') ??
    tiles[0];
  const points = selected ? seriesFor(facts, selected) : [];
  const visibleFigure = explained === undefined ? selected?.id : explained;
  const matches = selected
    ? all.filter(
        f =>
          dimension(f) === dimension(selected) &&
          f.period === asOf &&
          f.company !== id,
      )
    : [];
  const peerRecords = new Map<string, Figure | null>();
  for (const f of matches)
    peerRecords.set(
      f.company,
      peerRecords.has(f.company) || !numeric(f) ? null : f,
    );
  const comparable = [...peerRecords.values()].filter((f): f is Figure => !!f);
  const peerFilter = comparable.some(p => p.company === peers) ? peers : 'all';
  const included = comparable.filter(
    f => peerFilter === 'all' || peerFilter === f.company,
  );
  const related = selected ? peerContext(all, selected, included) : undefined;
  const peerMetric = related?.get(id);
  const documents = data?.documents ?? [];
  const filings = documents.filter(
    d => d.filing ?? (d.pages && !d.name.endsWith('.xlsx')),
  );
  const changes = data?.changes ?? [];
  const skippedPages = data?.skippedPages ?? [];
  const calls = data?.calls ?? [];
  const transcript = calls.find(c => c.transcript);
  // Anchor the call to a cited statement for this period and figure. The date
  // of a recording alone says nothing about which reporting period it covers.
  const markers = points.map((point, index) => {
    const call = calls.find(
      c =>
        c.transcript &&
        claims.some(
          claim =>
            claim.statement.documentId === 'call/' + c.id &&
            claim.period === point.period &&
            (claim.modelId === point.model ||
              point.inputs.some(id =>
                all.some(f => f.id === id && f.model === claim.modelId),
              )),
        ),
    );
    const filing = filings.find(f => point.document === f.id);
    return { point, index, call, filing };
  });
  const callPin = markers.filter(m => m.call).at(-1);
  const filingPin = markers.filter(m => m.filing && m !== callPin).at(-1);

  const uploaded = () => {
    onRefresh();
    refresh();
    setRevision(v => v + 1);
  };
  return (
    <>
      <TopBar
        title={data?.name ?? 'Company'}
        meta={[data?.ticker, data?.exchange, 'Watchlist']
          .filter(Boolean)
          .join(' · ')}
        notices={notices}
        onActivity={onActivity}
      >
        <input
          ref={picker}
          type="file"
          hidden
          accept=".pdf"
          multiple
          onChange={event => {
            const files = [...(event.target.files ?? [])];
            event.target.value = '';
            void importPdfs(files, id)
              .then(uploaded)
              .catch(e => {
                uploaded();
                setError(String(e));
              });
          }}
        />
        <Button onClick={() => picker.current?.click()}>
          <Upload />
          Add documents
        </Button>
        <Button disabled={!data} onClick={() => data && onAsk(data.name)}>
          <Plus />
          New thread
        </Button>
      </TopBar>
      <div className="company-toolbar">
        <nav aria-label="Company views">
          {tabs.map(item => (
            <button
              key={item}
              aria-current={item === tab ? 'page' : undefined}
              onClick={() => setTab(item)}
            >
              {item}
              {item === 'Claims'
                ? ' ' + claims.length
                : item === 'Calls'
                  ? ' ' + calls.length
                  : item === 'Documents'
                    ? ' ' + documents.length
                    : ''}
            </button>
          ))}
        </nav>
        <div>
          <select
            aria-label="Period"
            disabled={!periods.length}
            value={asOf ?? ''}
            onChange={e => {
              setPeriod(e.target.value);
              explain(undefined);
            }}
          >
            {!periods.length && <option value="">Period</option>}
            {periods.map(value => (
              <option key={value}>{value}</option>
            ))}
          </select>
          <select
            aria-label="Currency"
            disabled={!currencies.length}
            value={unit ?? ''}
            onChange={e => {
              setCurrency(e.target.value);
              explain(undefined);
            }}
          >
            {!currencies.length && <option value="">Currency</option>}
            {currencies.map(value => (
              <option key={value}>{value}</option>
            ))}
          </select>
          <select
            aria-label="Peers"
            value={peerFilter}
            onChange={event => {
              setPeers(event.target.value);
              explain(undefined);
            }}
          >
            <option value="all">{comparable.length} peers</option>
            {comparable.map(f => (
              <option key={f.id} value={f.company}>
                {f.name}
              </option>
            ))}
          </select>
        </div>
      </div>
      {error && (
        <p className="table-note" role="alert">
          {error}
        </p>
      )}
      {tab === 'Claims' ? (
        <Claims
          openDocument={openDocument}
          embedded
          entity={id}
          notices={notices}
          onActivity={onActivity}
          onRefresh={uploaded}
          onPlan={onPlan}
          onExplain={onExplain}
        />
      ) : (
        <div className="company-scroll">
          <div className="company-freshness">
            <span data-ready={!!filings.length}>
              <strong>Filings</strong>
              {filings.length ? date(filings[0].at) : 'None indexed'}
            </span>
            <span data-ready={!!transcript}>
              <strong>Transcripts</strong>
              {transcript ? (
                <button onClick={() => openCall(transcript.id)}>
                  {date(transcript.at)}
                </button>
              ) : (
                'None linked'
              )}
            </span>
            <span
              data-filing={freshness?.status}
              title={
                freshness &&
                'Usual reporting lag · ' + freshness.lagDays + ' days'
              }
            >
              <strong>{freshness?.status ?? 'Next expected'}</strong>
              {freshness?.expected ?? 'No date available'}
            </span>
            <span data-ready={!!facts.length}>
              <strong>Figures</strong>
              {facts.length ? 'Through ' + asOf : 'None resolved'}
            </span>
          </div>
          {freshness && ['Due', 'Late'].includes(freshness.status) && (
            <p className="table-note">
              Still missing the period ending {freshness.nextPeriod}.{' '}
              <Button onClick={() => picker.current?.click()}>
                Add filing
              </Button>
            </p>
          )}
          {!data && !error && (
            <p className="table-note">Opening company records…</p>
          )}
          {tab === 'Overview' && data && (
            <div className="company-body company-overview">
              {tiles.length ? (
                <div className="metric-tiles">
                  {tiles.map(f => {
                    const history = seriesFor(facts, f);
                    const open = claims.filter(
                      c =>
                        c.period === f.period &&
                        c.modelId === f.model &&
                        c.verdict !== 'supported' &&
                        !c.decisions.some(d => d.current),
                    );
                    return (
                      <button
                        key={f.id}
                        aria-pressed={f.id === selected?.id}
                        onClick={() => {
                          setMetric(dimension(f));
                          explain(f.id);
                        }}
                      >
                        <header>
                          {f.label}
                          {open.length > 0 && (
                            <VerdictChip tone={open[0].verdict}>
                              {open.length} claim{open.length === 1 ? '' : 's'}
                            </VerdictChip>
                          )}
                        </header>
                        <strong title={amount(f)}>{tileAmount(f)}</strong>
                        <footer>
                          <code title={f.period}>
                            {data.annual?.[f.id] ?? f.period}
                          </code>
                          {history.length > 1 && (
                            <LineChart width={78} height={28} data={history}>
                              <Line
                                dataKey="y"
                                stroke={
                                  selected?.id === f.id
                                    ? 'var(--chart-1)'
                                    : 'var(--icon-default)'
                                }
                                strokeWidth={1.5}
                                dot={false}
                                isAnimationActive={false}
                              />
                              <YAxis hide domain={['dataMin', 'dataMax']} />
                            </LineChart>
                          )}
                        </footer>
                      </button>
                    );
                  })}
                </div>
              ) : (
                <EmptyState
                  title="No comparable figures"
                  detail="Add a filing or review unresolved claims to populate this view."
                />
              )}
              <div className="company-panels">
                <section className="company-main">
                  <header>
                    <strong>
                      {selected?.label || 'Figures'}
                      {points.length
                        ? ', ' + periodCount(points.length, points[0].period)
                        : ''}
                    </strong>
                    <span className="type-mono-meta">
                      {selected?.unit === '%' ? 'Percent' : selected?.unit}
                    </span>
                    <SegmentedControl<'Chart' | 'Table'>
                      value={view}
                      label="Figure view"
                      onChange={setView}
                      options={[
                        { value: 'Chart', label: 'Chart' },
                        { value: 'Table', label: 'Table' },
                      ]}
                    />
                  </header>
                  {view === 'Chart' && points.length > 0 ? (
                    <div className="company-plot">
                      <ResponsiveContainer width="100%" height="100%">
                        <LineChart
                          data={points}
                          margin={{ top: 18, bottom: 16, right: 22, left: 0 }}
                        >
                          <CartesianGrid
                            vertical={false}
                            stroke="var(--border-subtle)"
                          />
                          <XAxis
                            dataKey="period"
                            tickLine={false}
                            stroke="var(--border-subtle)"
                            tick={{
                              fill: 'var(--text-tertiary)',
                              fontSize: 'var(--font-size-body-xs)',
                            }}
                          />
                          <YAxis
                            width={selected?.unit === '%' ? 34 : 76}
                            domain={['auto', 'auto']}
                            tickLine={false}
                            axisLine={false}
                            tick={{
                              fill: 'var(--text-tertiary)',
                              fontSize: 'var(--font-size-body-xs)',
                            }}
                          />
                          <Tooltip
                            content={({ active, payload }) => {
                              const item = payload?.[0]?.payload as
                                | Figure
                                | undefined;
                              return active && item ? (
                                <div className="company-tip">
                                  {item.period} · {amount(item)}
                                  <br />
                                  {item.source}
                                </div>
                              ) : null;
                            }}
                          />
                          <Line
                            dataKey="y"
                            type="linear"
                            isAnimationActive={false}
                            strokeWidth={2}
                            stroke="var(--chart-1)"
                            dot={points.length === 1}
                            activeDot={<PointEvidence select={explain} />}
                          />
                          {markers
                            .filter(m => m === callPin || m === filingPin)
                            .map(m => {
                              const call = m === callPin ? m.call : undefined;
                              const title = call ? call.title : m.filing?.name;
                              const label = call ? 'Call' : 'Filing';
                              const open = () =>
                                call
                                  ? openCall(call.id)
                                  : openDocument(m.point.document);
                              return (
                                <ReferenceDot
                                  key={m.point.id}
                                  x={m.point.period}
                                  y={m.point.y}
                                  r={4}
                                  fill="var(--bg-surface)"
                                  strokeWidth={2}
                                  stroke="var(--chart-1)"
                                  onClick={open}
                                  label={
                                    <ChartEvent
                                      label={label}
                                      title={title ?? label}
                                      open={open}
                                      left={m.index >= markers.length / 2}
                                      offset={call ? 0 : -24}
                                    />
                                  }
                                />
                              );
                            })}
                        </LineChart>
                      </ResponsiveContainer>
                    </div>
                  ) : (
                    <StatementTable facts={points} select={explain} />
                  )}
                  <div className="filing-changes">
                    <header>
                      <strong>Changed in this filing</strong>
                      <button
                        className="text-action"
                        onClick={() => setTab('Filing diff')}
                      >
                        Open filing diff
                        <ArrowRight />
                      </button>
                    </header>
                    {changes.slice(0, 3).map(change => (
                      <div key={change.section}>
                        <code>{change.section}</code>
                        <p>{change.after || change.before}</p>
                        <small>{change.kind}</small>
                      </div>
                    ))}
                    {!!skippedPages.length && (
                      <p>
                        Some pages need readable text. Open the filing diff to
                        review the gaps.
                      </p>
                    )}
                    {!changes.length && !skippedPages.length && (
                      <p>
                        {filings.length < 2
                          ? 'Add two filings to compare their wording.'
                          : 'No changes found in the available indexed sections.'}
                      </p>
                    )}
                  </div>
                </section>
                <aside>
                  {visibleFigure && (
                    <NumberCard
                      key={visibleFigure}
                      id={visibleFigure}
                      openDocument={openDocument}
                      onClose={() => explain(null)}
                    />
                  )}
                  <section className="company-peers">
                    <div className="peer-grid" data-extra={!!peerMetric}>
                      <strong>Peers</strong>
                      <span className="type-mono-meta" title={selected?.label}>
                        {selected?.label}
                      </span>
                      {peerMetric && (
                        <span
                          className="type-mono-meta"
                          title={peerMetric.label}
                        >
                          {peerMetric.label}
                        </span>
                      )}
                    </div>
                    {selected &&
                      [selected, ...included].map(f => {
                        const other = related?.get(f.company);
                        return (
                          <div
                            className="peer-grid"
                            data-extra={!!peerMetric}
                            data-self={f.company === id}
                            key={f.id}
                          >
                            <button
                              title={f.name}
                              onClick={() => openCompany(f.company)}
                            >
                              {f.name}
                            </button>
                            <button
                              aria-label={
                                'Explain ' +
                                f.name +
                                ' ' +
                                f.label +
                                ' ' +
                                amount(f)
                              }
                              title={amount(f)}
                              onClick={() => explain(f.id)}
                            >
                              <code>{tileAmount(f)}</code>
                            </button>
                            {peerMetric &&
                              (other ? (
                                <button
                                  aria-label={
                                    'Explain ' +
                                    f.name +
                                    ' ' +
                                    other.label +
                                    ' ' +
                                    amount(other)
                                  }
                                  title={amount(other)}
                                  onClick={() => explain(other.id)}
                                >
                                  <code>{tileAmount(other)}</code>
                                </button>
                              ) : (
                                <span aria-label="No comparable value">—</span>
                              ))}
                          </div>
                        );
                      })}
                    {!included.length && (
                      <p>No watchlist peers with a comparable value.</p>
                    )}
                  </section>
                </aside>
              </div>
            </div>
          )}
          {tab === 'Statements' && (
            <StatementTable facts={facts} select={onExplain} />
          )}
          {tab === 'Filing diff' && (
            <FilingDiff
              items={changes}
              documents={filings}
              skipped={skippedPages}
              open={openDocument}
            />
          )}
          {tab === 'Forensics' && (
            <Forensics changes={changes} claims={claims} />
          )}
          {tab === 'Calls' && data && (
            <div className="company-body company-calls">
              <header>
                <h2>Calls and webcasts</h2>
                <Button onClick={planCall}>
                  <Plus />
                  Plan a verification call
                </Button>
              </header>
              {!calls.length && (
                <EmptyState
                  title="No linked calls"
                  detail="Link a call plan or webcast to this company to see it here."
                />
              )}
              {calls.map(call => (
                <article key={call.id}>
                  <button onClick={() => openCall(call.id)}>
                    <strong>{call.title}</strong>
                    <small>
                      {call.kind === 'listen'
                        ? 'Webcast'
                        : call.kind === 'copilot'
                          ? 'Call notes'
                          : 'Verification call'}{' '}
                      · {date(call.at)}
                    </small>
                  </button>
                  <Tag outline>{call.status.replaceAll('_', ' ')}</Tag>
                  {call.transcript && (
                    <button
                      className="text-action"
                      onClick={() => openDocument('call/' + call.id)}
                    >
                      Open transcript
                    </button>
                  )}
                  <button
                    aria-label={'Open ' + call.title}
                    onClick={() => openCall(call.id)}
                  >
                    <ArrowRight />
                  </button>
                </article>
              ))}
            </div>
          )}
          {tab === 'Documents' && (
            <div className="module-list company-body">
              {documents.map(d => (
                <button key={d.id} onClick={() => openDocument(d.id)}>
                  <div>
                    <strong dir="auto">{d.name}</strong>
                    <p>{[d.period, date(d.at)].filter(Boolean).join(' · ')}</p>
                  </div>
                  {!!d.pages && <Tag outline>{d.pages} pages</Tag>}
                  <ArrowRight />
                </button>
              ))}
              {!documents.length && (
                <EmptyState
                  title="No documents yet"
                  detail="Add a filing to start reviewing it."
                />
              )}
            </div>
          )}
        </div>
      )}
    </>
  );
}

function PointEvidence({
  cx,
  cy,
  payload,
  select,
}: {
  cx?: number;
  cy?: number;
  payload?: Figure;
  select: (id: string) => void;
}) {
  if (!payload || cx == null || cy == null) return null;
  return (
    <circle
      cx={cx}
      cy={cy}
      r={5}
      fill="var(--bg-surface)"
      stroke="var(--chart-1)"
      strokeWidth={2}
      className="company-chart-point"
      onClick={() => select(payload.id)}
    >
      <title>
        {payload.period + ' · ' + amount(payload) + ' · Explain this number'}
      </title>
    </circle>
  );
}

function ChartEvent({
  viewBox,
  label,
  title,
  left,
  offset,
  open,
}: {
  viewBox?: { x?: number; y?: number };
  label: string;
  title: string;
  left: boolean;
  offset: number;
  open: () => void;
}) {
  if (viewBox?.x == null || viewBox.y == null) return null;
  const width = 134;
  const x = viewBox.x + (left ? -width - 10 : 16);
  const y = Math.max(0, viewBox.y + offset - 6);
  return (
    <g
      transform={'translate(' + x + ',' + y + ')'}
      className="company-chart-event"
      role="button"
      aria-label={'Open ' + label + ' · ' + title}
      tabIndex={0}
      onClick={open}
      onKeyDown={e => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          open();
        }
      }}
    >
      <title>{title}</title>
      <rect width={width} height={22} rx={4} />
      <text x={7} y={15}>
        {label} · {title.length > 13 ? title.slice(0, 12) + '…' : title}
      </text>
    </g>
  );
}

function StatementTable({
  facts,
  select,
}: {
  facts: Figure[];
  select: (id: string) => void;
}) {
  const periods = [...new Set(facts.map(f => f.period))].sort((a, b) =>
    comparePeriods(b, a),
  );
  if (!facts.length)
    return (
      <EmptyState
        title="No figures available"
        detail="No comparable figures are indexed."
      />
    );
  const groups = new Map(facts.map(f => [dimension(f), f]));
  return (
    <div className="company-statements">
      <table>
        <thead>
          <tr>
            <th>Metric</th>
            {periods.map(period => (
              <th key={period}>{period}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {[...groups].map(([key, f]) => (
            <tr key={key}>
              <th>
                {f.label}
                <small>{f.basis}</small>
              </th>
              {periods.map(period => {
                const values = facts.filter(
                  other => dimension(other) === key && other.period === period,
                );
                return (
                  <td key={period}>
                    {values.length
                      ? values.map(item => (
                          <button
                            key={item.id}
                            title={item.source}
                            onClick={() => select(item.id)}
                          >
                            {values.length > 1 && <small>{item.source}</small>}
                            {item.restated && <Tag>Restated</Tag>}
                            <code>{amount(item)}</code>
                          </button>
                        ))
                      : '—'}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function FilingDiff({
  items,
  documents,
  skipped,
  open,
}: {
  items: Diff[];
  documents: Filing[];
  skipped: number[];
  open: (id: string, page?: number) => void;
}) {
  if (documents.length < 2)
    return (
      <EmptyState
        title="Two filings needed"
        detail="Add another filing for this company to compare the wording side by side."
      />
    );
  const [current, earlier] = documents;
  function links(file: Filing, pages: number[] = []) {
    return pages.map(page => (
      <button
        type="button"
        key={page}
        className="text-action"
        title={file.name}
        aria-label={file.name + ', page ' + page}
        onClick={() => open(file.id, page)}
      >
        p. {page}
        <ArrowRight aria-hidden="true" />
      </button>
    ));
  }
  return (
    <div className="company-statements filing-diff">
      {!!skipped.length && (
        <details className="filing-unread">
          <summary>
            Not in what we have · {skipped.length}{' '}
            {skipped.length === 1 ? 'page' : 'pages'} skipped
          </summary>
          <p>
            Reliable text is missing on one or both sides. Check these pages in
            the originals or run OCR from the Library.
          </p>
          {[earlier, current].map(file => (
            <div key={file.id}>
              <strong>{file.name}</strong>
              {links(
                file,
                skipped.filter(p => p <= (file.pages ?? 0)),
              )}
            </div>
          ))}
        </details>
      )}
      <table>
        <thead>
          <tr>
            <th>Section</th>
            {[earlier, current].map(file => (
              <th key={file.id}>
                <button type="button" onClick={() => open(file.id)}>
                  {file.name} <ArrowRight aria-hidden="true" />
                </button>
                {file.period && <small>{file.period}</small>}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {items.map(item => (
            <tr key={item.section}>
              <th>
                {item.section}
                <small>{item.kind}</small>
              </th>
              <td>
                <p dir="auto">{item.before || '—'}</p>
                {links(earlier, item.beforePages)}
              </td>
              <td>
                <p dir="auto">{item.after || '—'}</p>
                {links(current, item.afterPages)}
              </td>
            </tr>
          ))}
          {!items.length && (
            <tr>
              <td colSpan={3}>
                {skipped.length
                  ? 'No changes to show in the comparable text.'
                  : 'No wording changes found in the indexed sections.'}
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
}

function Forensics({ claims, changes }: { claims: Claim[]; changes: Diff[] }) {
  const flags = claims.filter(c =>
    ['disputed', 'contradicted'].includes(c.verdict),
  );
  const [notice, setNotice] = useState('');
  const records = [
    ...flags.map(c => [
      c.verdict,
      c.title,
      c.filing?.value ?? '',
      c.cause ?? c.gap ?? '',
    ]),
    ...changes.map(d => [d.kind, d.section, d.before ?? '', d.after ?? '']),
  ];
  async function copy(format: string) {
    const rows = [['Type', 'Subject', 'Evidence', 'Change'], ...records];
    const quote = (value: string) =>
      '"' +
      (/^\s*[=+@-]/.test(value) ? "'" : '') +
      value.replaceAll('"', '""') +
      '"';
    const body =
      format === 'JSON'
        ? JSON.stringify(
            records.map(row =>
              Object.fromEntries(rows[0].map((name, i) => [name, row[i]])),
            ),
            null,
            2,
          )
        : format === 'CSV'
          ? rows.map(row => row.map(quote).join(',')).join('\r\n')
          : records
              .map(
                ([kind, subject, evidence, change]) =>
                  '### ' +
                  kind +
                  ' · ' +
                  subject +
                  '\n\n' +
                  evidence +
                  '\n\n' +
                  change,
              )
              .join('\n\n');
    try {
      await navigator.clipboard.writeText(body);
      setNotice('Copied as ' + format);
    } catch (error) {
      setNotice(String(error));
    }
  }
  return (
    <section className="forensic-list">
      <h2>
        {flags.length} claims need investigation across {changes.length} changed
        filing sections.
      </h2>
      <div>
        {['CSV', 'Markdown', 'JSON'].map(format => (
          <Button key={format} onClick={() => void copy(format)}>
            Copy {format}
          </Button>
        ))}{' '}
        {notice}
      </div>
      {flags.map(c => (
        <div className="cause-chain" key={c.id}>
          <div className="chain-step">
            <VerdictChip tone={c.verdict} />
            <p>{c.title}</p>
            <small>{c.statement.source}</small>
          </div>
          {c.filing && (
            <div className="chain-step">
              <span className="type-mono-meta">Filed figure</span>
              <p>
                {c.filing.value} {c.filing.unit}
              </p>
              <small>
                {c.filing.source} · page {c.filing.page}
              </small>
            </div>
          )}
          <div className="chain-step missing">
            <span className="type-mono-meta">Review</span>
            <p>{c.cause || c.gap}</p>
          </div>
        </div>
      ))}
      {changes.map(d => (
        <div key={d.section}>
          <strong>{d.section}</strong> · {d.kind}
          <p>{d.after || d.before}</p>
        </div>
      ))}
    </section>
  );
}
