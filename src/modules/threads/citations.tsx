import {
  createContext,
  useContext,
  useMemo,
  useState,
  type ReactNode,
} from 'react';
import type {
  EvidenceCard,
  GroundedAnswer,
  ThreadMessage,
} from '@contracts/index';

// Verification retains all offered cards if every proposed claim fails.
// Otherwise the returned cards can also include the inputs of derived claims.
export function citedCardIds(answer: GroundedAnswer) {
  if (!answer.coverage.cardsCited) return new Set<string>();
  if (answer.coverage.cardsCited === answer.cards.length) {
    return new Set(answer.cards.map(card => card.id));
  }
  return new Set([
    ...answer.claims.flatMap(claim => claim.cardIds),
    ...answer.charts.flatMap(chart => chart.cardIds),
  ]);
}

export interface EvidenceTurn {
  id: string;
  number: number;
  cited: boolean;
}

export interface AggregatedCard {
  identity: string;
  number: number;
  card: EvidenceCard;
  turns: EvidenceTurn[];
}

export function cardIdentity(card: EvidenceCard) {
  // A card id can be reused on the next turn. Keep distinct spans and
  // contradictory observations separate even when their labels are identical.
  const citation = card.citation;
  return JSON.stringify([
    card.sourceKind,
    card.kind,
    citation?.documentId,
    citation?.backendRecordId,
    citation?.recordAsOf,
    citation?.page,
    citation?.bbox,
    card.seriesKey,
    card.label,
    card.summary,
    card.values,
    card.asOf,
  ]);
}

export function aggregateCards(messages: ThreadMessage[]) {
  const byIdentity = new Map<string, AggregatedCard>();
  const references = new Map<EvidenceCard, AggregatedCard>();
  let turnNumber = 0;
  for (const message of messages) {
    if (message.role !== 'assistant') continue;
    turnNumber += 1;
    if (!message.grounding) continue;
    const cited = citedCardIds(message.grounding);
    for (const card of message.grounding.cards) {
      const identity = cardIdentity(card);
      let item = byIdentity.get(identity);
      if (!item) {
        item = { identity, number: byIdentity.size + 1, card, turns: [] };
        byIdentity.set(identity, item);
      }
      const turn = item.turns.at(-1);
      if (turn?.id === message.id) {
        turn.cited ||= cited.has(card.id);
      } else {
        item.turns.push({
          id: message.id,
          number: turnNumber,
          cited: cited.has(card.id),
        });
      }
      references.set(card, item);
    }
  }
  return { cards: [...byIdentity.values()], references };
}

const Citations = createContext<{
  index: ReturnType<typeof aggregateCards>;
  hover: string | null;
  highlight: (identity: string | null) => void;
} | null>(null);

export function CitationScope({
  children,
  index,
}: {
  children: ReactNode;
  index: ReturnType<typeof aggregateCards>;
}) {
  const [hover, highlight] = useState<string | null>(null);
  const value = useMemo(() => ({ index, hover, highlight }), [index, hover]);
  return <Citations.Provider value={value}>{children}</Citations.Provider>;
}

export function useCitations() {
  return useContext(Citations);
}

export function Cite({
  card,
  onEvidence,
  number,
  highlighted,
  onHighlight,
}: {
  card: EvidenceCard;
  number?: number;
  onEvidence?: (id: string) => void;
  highlighted?: boolean;
  onHighlight?: (active: boolean) => void;
}) {
  const context = useCitations();
  const row = context?.index.references.get(card);
  const mark = (active: boolean) => {
    if (onHighlight) onHighlight(active);
    else context?.highlight(active ? (row?.identity ?? null) : null);
  };
  return (
    <button
      type="button"
      data-highlighted={highlighted || undefined}
      className="evidence-reference"
      aria-label={`Open evidence ${number ?? row?.number ?? card.id}`}
      title={card.label}
      onMouseEnter={() => mark(true)}
      onMouseLeave={() => mark(false)}
      onFocus={() => mark(true)}
      onBlur={() => mark(false)}
      onClick={() => onEvidence?.(row?.identity ?? card.id)}
    >
      {number ?? row?.number ?? card.id}
    </button>
  );
}
