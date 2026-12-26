import { RotateCcw } from 'lucide-react';
import type { PinnedViewRefresh, TerminalNextAction } from '@contracts/index';
import { TerminalHistory } from '@/features/terminal/terminal-history';

export function PinnedViewCard({ refresh, onReadinessAction }: { refresh: PinnedViewRefresh; onReadinessAction?: (action: TerminalNextAction) => void }) {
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
        onReadinessAction={onReadinessAction}
        blocks={[refresh.block]}
        title="Live output"
        titleId="pinned-view-output-title"
        ephemeral
      />
    </section>
  );
}
