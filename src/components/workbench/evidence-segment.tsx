import { type AggregatedCard, useCitations } from '@/modules/threads/citations';
import type { ArtifactSummary, EvidenceCard } from '@contracts/index';
import { FileCheck2, ListFilter } from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useState } from 'react';

import { PdfDocumentScope } from '@/components/evidence/pdf-documents';
import { EvidenceRow, sourceLabel } from '@/components/workbench/evidence-row';
import type { WorkbenchSelection } from '@/store/ui-store';

interface EvidenceSegmentProps {
  cards: AggregatedCard[];
  artifacts: ArtifactSummary[];
  findingRows: ReactNode;
  hasFindings: boolean;
  selection: WorkbenchSelection | null;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onJump: (messageId: string) => void;
}

export function EvidenceSegment({
  cards,
  artifacts,
  findingRows,
  hasFindings,
  selection,
  onSelect,
  onJump,
}: EvidenceSegmentProps) {
  const hover = useCitations()?.hover;
  const sourceKinds = useMemo(
    () => [...new Set(cards.map(({ card }) => card.sourceKind))],
    [cards],
  );
  const [sourceFilter, setSourceFilter] = useState<
    EvidenceCard['sourceKind'] | 'all'
  >('all');
  useEffect(() => {
    if (selection?.kind === 'card') setSourceFilter('all');
  }, [selection]);
  useEffect(() => {
    if (sourceFilter !== 'all' && !sourceKinds.includes(sourceFilter))
      setSourceFilter('all');
  }, [sourceKinds, sourceFilter]);
  const filteredCards =
    sourceFilter === 'all' ||
    (hover &&
      cards.some(
        row => row.identity === hover && row.card.sourceKind !== sourceFilter,
      ))
      ? cards
      : cards.filter(({ card }) => card.sourceKind === sourceFilter);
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
      <div className="evidence-legend" aria-label="Evidence legend">
        <span>Filed figure</span>
        <span>Company statement</span>
        <span>Model reading</span>
        <span>Not in what we have</span>
        {sourceKinds.length > 1 && (
          <label
            className="source-filter"
            data-active={sourceFilter !== 'all'}
            title="Filter evidence by source"
          >
            <ListFilter />
            <select
              aria-label="Filter evidence by source"
              value={sourceFilter}
              onChange={e =>
                setSourceFilter(e.target.value as typeof sourceFilter)
              }
            >
              <option value="all">All sources</option>
              {sourceKinds.map(kind => (
                <option key={kind} value={kind}>
                  {sourceLabel(kind)}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      {sourceFilter !== 'all' && (
        <button
          type="button"
          className="clear-source-filter"
          onClick={() => setSourceFilter('all')}
        >
          {sourceLabel(sourceFilter)} · Show all
        </button>
      )}
      <PdfDocumentScope>
        <div className="workbench-card-list">
          {findingRows}
          {filteredCards.map(({ identity, card, number, turns }) => {
            const active =
              selection?.kind === 'card' &&
              (selection.cardId === identity || selection.cardId === card.id)
                ? selection
                : undefined;
            return (
              <EvidenceRow
                key={identity}
                card={card}
                number={number}
                highlighted={hover === identity || !!active?.compact}
                turns={turns}
                artifacts={artifacts}
                expanded={!!active && !active.compact}
                onSelect={next =>
                  onSelect(
                    next?.kind === 'card'
                      ? { ...next, cardId: identity }
                      : next,
                  )
                }
                onJump={onJump}
              />
            );
          })}
          {filteredCards.length === 0 && (
            <p className="workbench-filter-empty">
              No evidence matches this source filter.
            </p>
          )}
        </div>
      </PdfDocumentScope>
    </div>
  );
}
