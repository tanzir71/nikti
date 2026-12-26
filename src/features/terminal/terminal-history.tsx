import { Command, Pin, ShieldCheck } from 'lucide-react';
import type { PromotedView, TerminalBlock, TerminalNextAction } from '@contracts/index';
import { TerminalEmptyState } from '@/features/readiness/terminal-empty-state';
import { ChartView } from '@/features/charts/chart-view';
import { ResearchAnswerCard } from '@/features/research/research-answer-card';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';

export function TerminalHistory({
  blocks,
  paintDurations = {},
  onPin,
  onPromote,
  promotedViews = [],
  promotingBlockId = null,
  title = 'Terminal blocks',
  titleId = 'terminal-history-title',
  ephemeral = false,
  onReadinessAction,
  threadId,
}: {
  blocks: TerminalBlock[];
  paintDurations?: Record<string, number>;
  onPin?: (blockId: string) => void;
  onPromote?: (blockId: string) => void;
  promotedViews?: PromotedView[];
  promotingBlockId?: string | null;
  title?: string;
  titleId?: string;
  ephemeral?: boolean;
  onReadinessAction?: (action: TerminalNextAction) => void;
  threadId?: string;
}) {
  return (
    <section className="edit-history" aria-labelledby={titleId}>
      <div className="section-divider"><span id={titleId}>{title}</span></div>
      {blocks.map((block) => {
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
                    {block.output.columns.map((column) => {
                      const label = block.output.columnLabels?.[column];
                      return (
                        <th key={column}>
                          {label ?? column.replaceAll('_', ' ')}
                          {(label || block.output.columnProvenance?.[column]) ? (
                            <small>
                              {label ? ` · ${column}` : ''}
                              {block.output.columnProvenance?.[column] ? ` · ${block.output.columnProvenance[column]}` : ''}
                              {block.output.columnUnits?.[column] ? ` · ${block.output.columnUnits[column]}` : ''}
                            </small>
                          ) : null}
                        </th>
                      );
                    })}
                  </tr>
                </thead>
                <tbody>
                  {block.output.rows.map((row, index) => (
                    <tr key={`${block.id}:${index}`}>
                      {block.output.columns.map((column) => (
                        <td key={column}>{row[column] || '—'}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <TerminalEmptyState output={block.output} onAction={onReadinessAction} />
          )}
          {threadId && !ephemeral && <ResearchAnswerCard threadId={threadId} blockId={block.id} />}
          {threadId && !ephemeral && (
            <FollowUpBar
              threadId={threadId}
              anchorId={block.id}
              followUps={block.followUps ?? []}
              latest={blocks.at(-1)?.id === block.id}
            />
          )}
        </article>
        );
      })}
    </section>
  );
}
