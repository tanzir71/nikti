import { Command, Pin, RotateCcw, ShieldCheck } from 'lucide-react';
import type { PinnedViewRefresh, PromotedView, TerminalBlock } from '@contracts/index';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { ChartView } from '@/features/charts/chart-view';

export function TerminalHistory({
  threadId,
  blocks,
  paintDurations = {},
  onPin,
  onPromote,
  promotedViews = [],
  promotingBlockId = null,
  title = 'Terminal blocks',
  titleId = 'terminal-history-title',
  ephemeral = false,
}: {
  threadId?: string;
  blocks: TerminalBlock[];
  paintDurations?: Record<string, number>;
  onPin?: (blockId: string) => void;
  onPromote?: (blockId: string) => void;
  promotedViews?: PromotedView[];
  promotingBlockId?: string | null;
  title?: string;
  titleId?: string;
  ephemeral?: boolean;
}) {
  return (
    <section className="edit-history" aria-labelledby={titleId}>
      <div className="section-divider"><span id={titleId}>{title}</span></div>
      {blocks.map((block, index) => {
        const promoted = promotedViews.find((view) => view.sourceBlockId === block.id);
        const paintDuration = paintDurations[block.id];
        return (
        <article
          className={promoted ? 'edit-entry terminal-block reportable' : 'edit-entry terminal-block'}
          key={block.id}
        >
          <div className="edit-entry-meta">
            <span>{ephemeral ? 'Refreshed from manifest' : 'You'}</span>
            <div>
              <time>
                {new Date(block.createdAt).toLocaleTimeString([], {
                  hour: '2-digit',
                  minute: '2-digit',
                })}
              </time>
              {onPin && (
                <button
                  className="block-pin"
                  type="button"
                  onClick={() => onPin(block.id)}
                  aria-label={`Pin ${block.canonical.canonicalText} as the thread view`}
                >
                  <Pin /> Pin view
                </button>
              )}
              {promoted ? (
                <span className="reportable-block-label">
                  <ShieldCheck /> Reportable · receipt v{promoted.artifact.receipt?.receiptVersion}
                </span>
              ) : onPromote ? (
                <button
                  className="block-promote"
                  type="button"
                  onClick={() => onPromote(block.id)}
                  disabled={promotingBlockId === block.id}
                  aria-label={`Promote ${block.canonical.canonicalText} to a reportable section`}
                >
                  <ShieldCheck />
                  {promotingBlockId === block.id ? 'Promoting…' : 'Promote'}
                </button>
              ) : null}
            </div>
          </div>
          <p>{block.input}</p>
          <div className="command-preview compact-preview">
            <span><Command /> Executed command</span>
            <code>{block.canonical.canonicalText}</code>
            <small>
              {ephemeral ? 'Read-only refresh' : 'Persisted'} · {block.output.message} ·{' '}
              {block.citations.length} citations ·{' '}
              {paintDuration === undefined ? (
                `${block.durationMs} ms native execution`
              ) : (
                <span className={paintDuration < 100 ? 'latency-ok' : 'latency-regression'}>
                  {paintDuration} ms Enter-to-paint
                </span>
              )}
            </small>
          </div>
          {block.output.rows.length > 0 && block.output.reason && <p role="status" className="source-warning">{block.output.reason}</p>}
          {block.output.chartNote && <p className="chart-methodology">{block.output.chartNote}</p>}
          {block.output.chart && block.output.chart.draft.kind.type !== 'table' && <ChartView spec={block.output.chart} />}
          {block.output.rows.length > 0 ? (
            <div className="terminal-result-scroll">
              <table className="terminal-result-table">
                <thead>
                  <tr>
                    {block.output.columns.map((column) => (
                      <th key={column}>{column.replaceAll('_', ' ')}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {block.output.rows.map((row, index) => (
                    <tr key={`${block.id}:${index}`}>
                      {block.output.columns.map((column) => (
                        <td key={column} dir="auto">{row[column] || '—'}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="terminal-empty-result">No indexed records matched this command.</p>
          )}
          {threadId && block.followUps.length > 0 && (
            <FollowUpBar
              threadId={threadId}
              anchorId={block.id}
              followUps={block.followUps}
              latest={index === blocks.length - 1}
            />
          )}
        </article>
        );
      })}
    </section>
  );
}

export function PinnedViewCard({ refresh }: { refresh: PinnedViewRefresh }) {
  return (
    <section className={refresh.stale ? 'pinned-view-refresh stale' : 'pinned-view-refresh'}>
      <header>
        <div>
          <span><RotateCcw /> Refreshed pinned view</span>
          <p>The stored binding was rerun without adding a block to this thread’s audit history.</p>
        </div>
        <strong>
          {refresh.stale
            ? `Older manifest${refresh.currentPeriod ? ` · current ${refresh.currentPeriod}` : ''}`
            : 'Current'}
        </strong>
      </header>
      <TerminalHistory
        blocks={[refresh.block]}
        title="Live output"
        titleId="pinned-view-output-title"
        ephemeral
      />
    </section>
  );
}
