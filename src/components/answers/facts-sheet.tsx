import type { EvidenceCard } from '@contracts/index';

export function FactsSheet({ cards }: { cards: EvidenceCard[] }) {
  const lines = cards.filter(card => card.kind === 'public_observation').slice(0, 12);
  return <ol className="facts-sheet" aria-label="Grounding facts sheet">{lines.map((card, index) => <li key={card.id}><code>[P{index + 1}]</code> {card.label} · {card.values.period ?? card.seriesKey?.period} · {card.values.display}{card.values.unitLabel} · {card.values.sourceLine}</li>)}</ol>;
}
