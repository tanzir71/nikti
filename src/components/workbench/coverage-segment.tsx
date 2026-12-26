import type { ThreadMessage } from '@contracts/index';
import { WorkspaceFiles } from '@/modules/threads/files';
import { ShieldCheck } from 'lucide-react';

export interface CoverageRollup {
  cardsOffered: number;
  cardsCited: number;
  claimsAccepted: number;
  claimsRejected: number;
  reasons: Map<string, number>;
  entities: string[];
  periods: string[];
  gaps: string[];
  surveillanceGaps: string[];
  staleCards: Array<{ id: string; label: string; asOf: string }>;
}

export function CoverageSegment({ messages = [], coverage, resyncing, onResync }: { messages?: ThreadMessage[]; coverage: CoverageRollup; resyncing: boolean; onResync?: () => void }) {
  return (
    <div className="workbench-coverage">
      <div className="workbench-coverage-stat"><ShieldCheck /><span><strong>{coverage.claimsAccepted}</strong> verified claims</span></div>
      <div className="workbench-coverage-grid">
        <div><span>Evidence cards</span><strong>{coverage.cardsCited} / {coverage.cardsOffered}</strong></div>
        <div><span>Claims dropped</span><strong>{coverage.claimsRejected}</strong></div>
      </div>
      <WorkspaceFiles messages={messages} />
      {coverage.entities.length > 0 && <ChipGroup label="Entities" items={coverage.entities} />}
      {coverage.periods.length > 0 && <ChipGroup label="Periods" items={coverage.periods} />}
      {coverage.reasons.size > 0 && (
        <section className="workbench-rejections">
          <strong>Why claims were dropped</strong>
          {[...coverage.reasons].map(([reason, count]) => (
            <p key={reason}><span>{reason}</span><em>{count}</em></p>
          ))}
        </section>
      )}
      {coverage.gaps.length > 0 && (
        <section className="workbench-rejections workbench-open-gaps">
          <strong>Open data gaps</strong>
          {coverage.gaps.map((gap) => <p key={gap}><span>{gap}</span></p>)}
        </section>
      )}
      {coverage.staleCards.length > 0 && (
        <section className="workbench-rejections workbench-stale-sources">
          <header><strong>Stale sources</strong>{onResync && <button type="button" disabled={resyncing} onClick={onResync}>{resyncing ? 'Re-syncing…' : 'Re-sync'}</button>}</header>
          {coverage.staleCards.map((card) => <p key={card.id}><span>{card.label}</span><em>{new Date(card.asOf).toLocaleDateString()}</em></p>)}
        </section>
      )}
      {coverage.surveillanceGaps.length > 0 && (
        <section className="workbench-rejections workbench-surveillance-gaps">
          <strong>Surveillance coverage gaps</strong>
          {coverage.surveillanceGaps.map((gap) => <p key={gap}><span>{gap}</span></p>)}
        </section>
      )}
    </div>
  );
}

function ChipGroup({ label, items }: { label: string; items: string[] }) {
  return <section className="workbench-chip-group"><strong>{label}</strong><div>{items.map((item) => <span key={item}>{item}</span>)}</div></section>;
}
