import { Check, CircleAlert, CircleDashed } from 'lucide-react';

import type { ReindexStatus } from '@contracts/index';

export function ReindexStrip({ status }: { status: ReindexStatus }) {
  if (status.state === 'idle') return null;
  return (
    <div className={`reindex-strip ${status.state}`} role="status" data-reindex-state={status.state}>
      {status.state === 'running' ? (
        <CircleDashed className="spin" aria-hidden="true" />
      ) : status.state === 'failed' ? (
        <CircleAlert aria-hidden="true" />
      ) : (
        <Check aria-hidden="true" />
      )}
      <span>{status.message}</span>
    </div>
  );
}
