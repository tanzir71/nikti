import { useState } from 'react';
import {
  ArrowRight,
  FileDiff,
  FileText,
  Scale,
  PhoneCall,
  TriangleAlert,
  Workflow,
} from 'lucide-react';
import {
  Button,
  SegmentedControl,
  Tag,
  VerdictChip,
  type VerdictTone,
} from '@/ui';
import { clockTime, elapsed, type DeskData, type DeskChange } from './data';

type Filter = 'all' | 'finding' | 'run' | 'call';
const kinds = {
  document: FileText,
  finding: TriangleAlert,
  run: Workflow,
  call: PhoneCall,
};
const options = [
  { value: 'all', label: 'All' },
  { value: 'finding', label: 'Findings' },
  { value: 'run', label: 'Runs' },
  { value: 'call', label: 'Calls' },
] as const;
function tone(status: string): VerdictTone {
  switch (status.toLowerCase()) {
    case 'high flag':
    case 'high':
    case 'critical':
    case 'failed':
    case 'contradicted':
      return 'contradicted';
    case 'medium':
    case 'disputed':
    case 'needs_you':
    case 'review':
    case 'partial':
      return 'disputed';
    case 'answered':
    case 'completed':
    case 'done':
    case 'supported':
      return 'supported';
    case 'new':
    case 'running':
      return 'accent';
    default:
      return 'unverified';
  }
}

function statusLabel(status: string) {
  const label = status.replaceAll('_', ' ');
  switch (label.toLowerCase()) {
    case 'completed':
      return 'Done';
    case 'high':
      return 'High flag';
    case 'needs you':
      return 'Needs you';
    default:
      return label.charAt(0).toUpperCase() + label.slice(1);
  }
}

type PanelState = { pending?: boolean; error?: string };

export function DeskPlaceholder({
  label,
  rows,
}: {
  label: string;
  rows: number;
}) {
  return (
    <div className="desk-placeholder" role="status" aria-label={label}>
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} aria-hidden="true">
          <i />
          <i />
          <i />
        </div>
      ))}
    </div>
  );
}

export function Changes({
  data,
  error,
  pending,
  onSelect,
  onRefresh,
  onSample,
  sample,
}: PanelState & {
  data?: DeskData;
  onSelect: (item: DeskChange) => void;
  onRefresh?: () => void;
  onSample: () => void;
  sample: boolean;
}) {
  const [filter, setFilter] = useState<Filter>('all');
  const items =
    data?.changes.filter(
      change => filter === 'all' || change.kind === filter,
    ) ?? [];
  return (
    <section className="desk-changes">
      <header>
        <h2>Since you were last here</h2>
        {data && (
          <Tag>
            {items.length} {items.length === 1 ? 'change' : 'changes'}
          </Tag>
        )}
        <SegmentedControl<Filter>
          options={options}
          label="Filter changes"
          value={filter}
          onChange={setFilter}
        />
      </header>
      {items.map(item => {
        const Icon =
          item.id.startsWith('tracked/') ||
          (item.kind === 'finding' && item.status.toLowerCase() === 'review')
            ? Scale
            : item.kind === 'document' &&
                item.status.toLowerCase() === 'unexplained'
              ? FileDiff
              : kinds[item.kind];
        const date = new Date(item.at * 1000);
        return (
          <button
            className="change-row"
            type="button"
            key={JSON.stringify([item.id, item.companyId])}
            onClick={() => onSelect(item)}
          >
            <span className="change-icon">
              <Icon />
            </span>
            <span className="change-title">
              <strong dir="auto">{item.title}</strong>
              {item.symbol && <small>{item.symbol}</small>}
            </span>
            <span className="change-detail" dir="auto">
              {item.detail}
            </span>
            <VerdictChip tone={tone(item.status)}>
              {statusLabel(item.status)}
            </VerdictChip>
            <time dateTime={date.toISOString()} title={date.toLocaleString()}>
              {date.toDateString() === new Date().toDateString()
                ? clockTime(item.at)
                : elapsed(item.at)}
            </time>
          </button>
        );
      })}
      {pending ? (
        <DeskPlaceholder label="Loading local changes" rows={6} />
      ) : error ? (
        <div className="desk-quiet" role="alert">
          <span title={error}>Couldn’t load the Desk from this workspace.</span>
          {onRefresh && <Button onClick={onRefresh}>Try again</Button>}
        </div>
      ) : (
        !items.length && (
          <div className="desk-quiet">
            {filter === 'all' ? (
              <>
                <span>Nothing has changed since you were last here.</span>
                {!sample && (
                  <Button onClick={onSample}>Explore the sample</Button>
                )}
              </>
            ) : (
              <span>
                No {options.find(o => o.value === filter)?.label.toLowerCase()}{' '}
                since your last visit.
              </span>
            )}
          </div>
        )
      )}
    </section>
  );
}

export function WatchlistCard({
  data,
  pending,
  error,
  onAdd,
  onOpen,
  onAsk,
}: PanelState & {
  data?: DeskData;
  onAdd: () => void;
  onOpen: () => void;
  onAsk: (name: string, id: string) => void;
}) {
  const companies = data?.companies ?? [];
  const flagged = new Set(
    data?.changes
      .filter(item => tone(item.status) === 'contradicted')
      .map(item => item.companyId),
  );
  function watchStatus(company: DeskData['companies'][number]) {
    const filing = data?.freshness?.[company.id];
    const urgent = flagged.has(company.id);
    const text = company.changes
      ? company.changes + ' new'
      : company.review
        ? 'review'
        : filing?.status === 'Current'
          ? 'current'
          : (filing?.status.toLowerCase() ?? '—');
    const description = [
      company.changes > 0 ? company.changes + ' new' : '',
      company.review && 'Needs review',
      filing && filing.status + ' · expected ' + filing.expected,
    ]
      .filter(Boolean)
      .join(' · ');
    return (
      <span
        title={description || 'No recent changes'}
        aria-label={description || 'No recent changes'}
        data-filing={
          company.changes || company.review ? undefined : filing?.status
        }
        data-changed={company.changes > 0 || company.review}
        data-urgent={urgent}
      >
        {text}
      </span>
    );
  }
  return (
    <section className="desk-card desk-watchlist">
      <header>
        <h2>Watchlist</h2>
        {data && (
          <small>
            {companies.length}{' '}
            {companies.length === 1 ? 'company' : 'companies'}
          </small>
        )}
      </header>
      {companies.slice(0, 6).map(company => (
        <button
          key={company.id}
          className="watch-row"
          onClick={() => onAsk(company.name, company.id)}
        >
          <span title={company.symbol ?? undefined}>
            {company.symbol || '—'}
          </span>
          <span title={company.name}>{company.name}</span>
          {watchStatus(company)}
        </button>
      ))}
      {pending ? (
        <DeskPlaceholder label="Loading watchlist" rows={6} />
      ) : error ? (
        <p>Watchlist summary unavailable.</p>
      ) : (
        !companies.length && (
          <p>Follow companies to see their latest filings and findings.</p>
        )
      )}
      <button
        className="desk-link"
        onClick={companies.length || pending || error ? onOpen : onAdd}
      >
        {companies.length || pending || error
          ? 'Open watchlist'
          : 'Add companies'}
        <ArrowRight />
      </button>
    </section>
  );
}

export function TonightCard({
  data,
  pending,
  error,
  onResume,
  onPlans,
}: PanelState & {
  data?: DeskData;
  onPlans?: () => void;
  onResume: (id: string, kind?: string) => void;
}) {
  const tomorrow = new Date();
  tomorrow.setDate(tomorrow.getDate() + 1);
  tomorrow.setHours(8, 0, 0, 0);
  const due =
    data?.schedule.filter(item => item.at * 1000 < tomorrow.getTime()) ?? [];
  return (
    <section className="desk-card desk-tonight">
      <header>
        <h2>Tonight</h2>
        <small>On this device</small>
      </header>
      {pending ? (
        <DeskPlaceholder label="Loading tonight’s schedule" rows={3} />
      ) : error ? (
        <p>Schedule unavailable.</p>
      ) : due.length ? (
        due.map((item, i) => (
          <button
            className="schedule-row"
            key={item.threadId + i}
            onClick={() => onResume(item.threadId, item.kind)}
          >
            <time>{clockTime(item.at)}</time>
            <span>{item.title}</span>
            <small>
              {item.kind === 'call'
                ? 'Call plan'
                : item.at * 1000 <= Date.now()
                  ? 'Due'
                  : 'Scheduled'}
            </small>
          </button>
        ))
      ) : (
        !data?.pendingCalls && <p>No runs scheduled for tonight.</p>
      )}
      {!!data?.pendingCalls && (
        <button type="button" className="schedule-row" onClick={onPlans}>
          <time>—</time>
          <span>
            {data.pendingCalls} call{' '}
            {data.pendingCalls === 1 ? 'plan' : 'plans'} to review
          </span>
          <small className="plan-link">Review</small>
        </button>
      )}
    </section>
  );
}
