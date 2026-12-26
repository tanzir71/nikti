import type { FetchReport, ThreadMessage } from '@contracts/index';
import { ChevronRight, CircleCheck, CircleAlert } from 'lucide-react';
import { RequestContextDetails } from '@/components/threads/message-context';
import { citedCardIds } from './citations';
import { sourceCounts, SourceChecks } from './source-checks';
import type { ReactNode } from 'react';

export function TurnSummary({
  message,
  previous,
  report,
  children,
}: {
  message: ThreadMessage;
  previous?: ThreadMessage;
  report?: FetchReport;
  children?: ReactNode;
}) {
  const answer = message.grounding;
  const planned = new Set(report?.frame.sources).size;
  const receipts = report?.receipts ?? [];
  const elapsed =
    previous?.role === 'user'
      ? Math.round(
          (Date.parse(message.createdAt) - Date.parse(previous.createdAt)) /
            1000,
        )
      : 0;
  const cards = answer?.cards ?? [];
  const cited = answer ? citedCardIds(answer) : new Set<string>();
  const count = new Set(
    cards
      .filter(card => cited.has(card.id) && card.sourceKind !== 'derived')
      .map(
        card =>
          card.citation?.documentId ?? card.seriesKey?.entityId ?? card.id,
      ),
  ).size;
  const { attempted, skipped, failed, pending } = sourceCounts(receipts);
  const localReview = cards.some(c => c.id.startsWith('ledger:statement:'));
  const reading = cards.some(c => c.id.startsWith('pilot:reading:'));
  const missing = answer && !cards.length && answer.unsupported.length > 0;
  const incomplete = report?.frame.sources.some(
    source => !receipts.some(receipt => receipt.source === source),
  );
  const title = [
    planned
      ? `Planned ${planned} source ${planned === 1 ? 'check' : 'checks'}`
      : '',
    attempted
      ? planned
        ? 'ran ' + attempted
        : 'Ran ' +
          attempted +
          (attempted === 1 ? ' source check' : ' source checks')
      : '',
    failed ? failed + ' failed' : '',
    skipped ? skipped + ' skipped' : '',
  ]
    .filter(Boolean)
    .join(', ');
  return (
    <details className="turn-summary">
      <summary>
        {failed || skipped || pending || incomplete || missing ? (
          <CircleAlert className="turn-partial" />
        ) : (
          <CircleCheck />
        )}
        <strong>
          {title ||
            (localReview
              ? 'Checked the claim against saved evidence'
              : reading
                ? 'Read the selected row from the Library'
                : missing
                  ? 'No matching evidence'
                  : 'How this was answered')}
        </strong>
        <span>
          {[
            count ? `${count} ${count === 1 ? 'source' : 'sources'}` : '',
            elapsed > 0 ? `${elapsed}s` : '',
            localReview || reading
              ? 'on this device'
              : report?.offline
                ? 'offline sources'
                : '',
          ]
            .filter(Boolean)
            .join(' · ')}
        </span>
        <ChevronRight />
      </summary>
      <div className="turn-plan">
        <SourceChecks receipts={receipts} planned={report?.frame.sources} />
        {missing ? (
          <p className="turn-outcome">No records supported an answer.</p>
        ) : answer ? (
          <>
            <p>Compare each statement with its evidence.</p>
            <p className="turn-outcome">
              {answer.coverage.claimsAccepted} verified ·{' '}
              {answer.coverage.claimsRejected} dropped ·{' '}
              {answer.coverage.cardsCited} of {answer.coverage.cardsOffered}{' '}
              cards cited
            </p>
          </>
        ) : null}
        {children}
        <RequestContextDetails messageId={message.id} report={report} />
      </div>
    </details>
  );
}
