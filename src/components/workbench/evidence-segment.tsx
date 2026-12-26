import type { ArtifactSummary, EvidenceCard } from '@contracts/index';
import { FileCheck2 } from 'lucide-react';
import { type ReactNode, useMemo, useState } from 'react';

import { EvidenceRow, sourceLabel } from '@/components/workbench/evidence-row';
import type { WorkbenchSelection } from '@/store/ui-store';

export interface AggregatedCard {
  identity: string;
  card: EvidenceCard;
  messageIds: string[];
}

interface EvidenceSegmentProps {
  cards: AggregatedCard[];
  artifacts: ArtifactSummary[];
  findingRows: ReactNode;
  hasFindings: boolean;
  selection: WorkbenchSelection | null;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onJump: (messageId: string) => void;
}

export function EvidenceSegment({ cards, artifacts, findingRows, hasFindings, selection, onSelect, onJump }: EvidenceSegmentProps) {
  const sourceKinds = useMemo(() => [...new Set(cards.map(({ card }) => card.sourceKind))], [cards]);
  const [sourceFilter, setSourceFilter] = useState<EvidenceCard['sourceKind'] | 'all'>('all');
  const filteredCards = sourceFilter === 'all' ? cards : cards.filter(({ card }) => card.sourceKind === sourceFilter);
  if (cards.length === 0 && !hasFindings) {
    return (
      <div className="evidence-empty">
        <FileCheck2 />
        <h3>No cited evidence</h3>
        <p>Grounded sources used by this thread will collect here.</p>
      </div>
    );
  }
  return (
    <div className="workbench-evidence-segment">
      {sourceKinds.length > 1 && (
        <div className="workbench-source-filters" aria-label="Filter evidence by source kind">
          <button type="button" className={sourceFilter === 'all' ? 'active' : undefined} onClick={() => setSourceFilter('all')}>All</button>
          {sourceKinds.map((sourceKind) => (
            <button type="button" key={sourceKind} className={sourceFilter === sourceKind ? 'active' : undefined} onClick={() => setSourceFilter(sourceKind)}>
              {sourceLabel(sourceKind)}
            </button>
          ))}
        </div>
      )}
      <div className="workbench-card-list">
        {findingRows}
        {filteredCards.map(({ identity, card, messageIds }) => (
          <EvidenceRow
            key={identity}
            card={card}
            messageIds={messageIds}
            artifacts={artifacts}
            expanded={selection?.kind === 'card' && selection.cardId === card.id}
            onSelect={onSelect}
            onJump={onJump}
          />
        ))}
        {filteredCards.length === 0 && <p className="workbench-filter-empty">No evidence matches this source filter.</p>}
      </div>
    </div>
  );
}
