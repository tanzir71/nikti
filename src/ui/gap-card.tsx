import { dispatchNext } from '@/components/follow-ups/next-action';
import type { FetchReport, NextAction } from '@contracts/index';
import { OpenQuestion } from '@/modules/threads/open-question';
import { ArrowRight } from 'lucide-react';
import { SourceBadge, sourceLabel, sourceMessage } from './source-badge';

export function GapCard({
  report,
  question,
  missing,
  evidenceCount = 0,
}: {
  question?: string;
  report: FetchReport;
  missing?: string;
  evidenceCount?: number;
}) {
  // Source planning counts standardized claims. The response can also contain
  // raw cached observations that have not been mapped to those models yet.
  const unavailable = report.receipts.filter(
    receipt => receipt.status === 'failed' || receipt.status === 'skipped',
  );
  if (!missing && evidenceCount > 0 && !unavailable.length) return null;
  const hasRows =
    evidenceCount > 0 || report.receipts.some(receipt => receipt.rows > 0);
  if (
    !missing &&
    hasRows &&
    !unavailable.length &&
    report.nextActions.length === 0
  )
    return null;
  const receiptBySource = new Map(
    report.receipts.map(receipt => [receipt.source, receipt]),
  );
  const sources = Array.from(
    new Set([
      ...report.frame.sources,
      ...report.receipts.map(receipt => receipt.source),
    ]),
  );
  const partial = !missing && hasRows && unavailable.length > 0;
  const explanation = (partial ? unavailable : report.receipts)
    .map(sourceMessage)
    .find(Boolean);
  const detail =
    missing ??
    (report.offline
      ? 'External access was disabled for this request.'
      : explanation ||
        (partial
          ? 'Some sources could not be checked.'
          : 'No matching cached evidence was found.'));
  // Older reports may name just one connector, even if several were off.
  const actions: NextAction[] = report.nextActions.slice(0, 5);
  if (!report.offline) {
    for (const receipt of unavailable) {
      if (receipt.status !== 'skipped' || receipt.message !== 'disabled')
        continue;
      if (
        !actions.some(
          action =>
            action.action === 'enable_source' &&
            action.connectorId === receipt.source,
        )
      ) {
        actions.push({ action: 'enable_source', connectorId: receipt.source });
      }
    }
  }
  return (
    <OpenQuestion
      detail={detail}
      question={question}
      title={partial ? 'Additional sources were unavailable' : undefined}
      sources={
        sources.length > 0 && (
          <div className="gap-sources">
            {sources.map(source => (
              <SourceBadge
                key={source}
                source={source}
                status={receiptBySource.get(source)?.status}
              />
            ))}
          </div>
        )
      }
    >
      {actions.map((action, index) => (
        <button type="button" key={index} onClick={() => dispatchNext(action)}>
          {actionLabel(action)}
          <ArrowRight />
        </button>
      ))}
    </OpenQuestion>
  );
}

function actionLabel(action: NextAction) {
  if (action.action === 'attach_filing') return 'Attach a filing';
  if (action.action === 'import_workbook') return 'Import a workbook';
  if (action.action === 'enable_source')
    return 'Review access to ' + sourceLabel(action.connectorId);
  if (action.action === 'confirm_entity') return 'Choose company';
  if (action.action === 'run_skill') return `Run /${action.skillId}`;
  if (action.action === 'ask_as_general') return 'Ask as a general question';
  return 'Clarify request';
}
