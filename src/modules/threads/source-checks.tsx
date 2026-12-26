import type { FetchReceipt } from '@contracts/index';
import { SourceBadge, sourceLabel, sourceMessage } from '@/ui/source-badge';

export function sourceCounts(receipts: FetchReceipt[]) {
  let checked = 0;
  let failed = 0;
  let skipped = 0;
  let pending = 0;
  // During a fetch, receipts are filled in by ordinal and can arrive out of order.
  receipts.forEach(({ status }) => {
    switch (status) {
      case 'ok':
      case 'empty':
      case 'cache_hit':
        checked++;
        break;
      case 'failed':
        failed++;
        break;
      case 'skipped':
        skipped++;
        break;
      default:
        pending++;
    }
  });
  return { checked, failed, skipped, pending, attempted: checked + failed };
}

export function SourceChecks({
  receipts,
  planned = [],
  live = false,
}: {
  receipts: FetchReceipt[];
  planned?: readonly string[];
  live?: boolean;
}) {
  const recorded = receipts.filter(Boolean);
  const remaining = [...new Set(planned)].filter(
    source => !recorded.some(r => r.source === source),
  );
  if (!recorded.length && !remaining.length) return null;
  const { checked, failed, skipped, pending } = sourceCounts(recorded);
  const outcome = [
    checked ? checked + ' checked' : '',
    failed ? failed + ' failed' : '',
    skipped ? skipped + ' skipped' : '',
    pending ? pending + (live ? ' in progress' : ' unfinished') : '',
    remaining.length
      ? remaining.length + (live ? ' waiting' : ' without a recorded result')
      : '',
  ].filter(Boolean);

  return (
    <section className="turn-checks" aria-label="Source checks">
      <p>Look for records that address this question.</p>
      <ul>
        {recorded.map((receipt, index) => {
          const hasResult = ['ok', 'cache_hit', 'empty'].includes(
            receipt.status,
          );
          return (
            <li key={receipt.source + index}>
              <SourceBadge source={receipt.source} status={receipt.status} />
              <span>{receipt.status.replaceAll('_', ' ')}</span>
              {hasResult && (
                <span>
                  {receipt.rows} {receipt.rows === 1 ? 'row' : 'rows'}
                </span>
              )}
              {receipt.message && (
                <small dir="auto">{sourceMessage(receipt)}</small>
              )}
            </li>
          );
        })}
        {remaining.map(source => (
          <li key={source}>
            <span>{sourceLabel(source)}</span>
            <span>planned</span>
          </li>
        ))}
      </ul>
      <p className="turn-outcome">{outcome.join(' · ')}</p>
    </section>
  );
}
