import type { FetchReceipt } from '@contracts/index';
import { SourceBadge, sourceMessage } from './source-badge';

export function ReceiptList({ receipts }: { receipts: FetchReceipt[] }) {
  if (receipts.length === 0) return null;
  return (
    <details className="fetch-receipts">
      <summary>
        Sources checked <span>{receipts.length}</span>
      </summary>
      <ul>
        {receipts.map((receipt, index) => (
          <li key={receipt.source + index}>
            <SourceBadge source={receipt.source} status={receipt.status} />
            <span>{receipt.status.replaceAll('_', ' ')}</span>
            {(['ok', 'cache_hit', 'empty'].includes(receipt.status) ||
              receipt.rows > 0) && (
              <strong>
                {receipt.rows} {receipt.rows === 1 ? 'row' : 'rows'}
              </strong>
            )}
            {receipt.asOf && <time>{receipt.asOf}</time>}
            {receipt.message && (
              <small dir="auto">{sourceMessage(receipt)}</small>
            )}
            <small>
              {receipt.attribution} · {receipt.licence}
            </small>
          </li>
        ))}
      </ul>
    </details>
  );
}
