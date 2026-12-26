import type { EvidenceCard } from '@contracts/index';
export { DefaultChip } from './default-chip';

interface ConceptAnswerCardProps {
  cards: EvidenceCard[];
  onEvidence?: (cardId: string) => void;
}

export function ConceptAnswerCard({ cards, onEvidence }: ConceptAnswerCardProps) {
  const points = cards
    .filter(card => card.kind === 'public_observation' && card.id.startsWith('pack:'))
    .sort((left, right) => (right.seriesKey?.periodOrdinal ?? 0) - (left.seriesKey?.periodOrdinal ?? 0));
  const latest = points[0];
  if (!latest) return null;
  const values = latest.values;
  const reconciliation = values.reconciliation;
  const checkedAt = Number(values.checkedAt || 0);

  return <article className="concept-answer-card" dir="auto">
    <header><div><span className="eyebrow">Saudi official data</span><h3>{latest.label}</h3></div><strong>{values.period ?? latest.seriesKey?.period}</strong></header>
    <div className="concept-answer-main">
      <div><span className="concept-answer-value">{values.display}</span><span className="concept-answer-unit">{values.unitLabel}</span><p>{changeText(values.direction, values.previousYear, values.unitLabel)}</p></div>
      <Sparkline cards={points} />
    </div>
    <div className="concept-answer-badges">
      {reconciliation === 'match' || reconciliation === 'within_tolerance' ? <span className="good">✓ Matches NSDP</span> : null}
      {reconciliation === 'mismatch' ? <span className="warning">⚠ Differs from NSDP — compare</span> : null}
      {values.stale === 'true' && <span className="warning">Not updated since {values.publisherAsOf ?? values.period}</span>}
      {values.revisedFrom && <span title={`Revised from ${values.revisedFrom}`}>Revised</span>}
      {values.formula && <span className="formula">{values.formula}</span>}
    </div>
    <footer>
      <div><strong>{values.sourceLine}</strong><small>Published {values.publisherAsOf ?? values.period}{checkedAt ? ` · checked ${new Date(checkedAt * 1000).toLocaleDateString()}` : ''}</small></div>
      {latest.citation && <button type="button" className="evidence-reference" onClick={() => onEvidence?.(latest.id)}>Source</button>}
    </footer>
  </article>;
}

function changeText(direction?: string, previous?: string, unit?: string) {
  if (!previous) return 'Latest published observation';
  if (direction === 'up') return `Up from ${previous}${unit ?? ''} a year earlier`;
  if (direction === 'down') return `Down from ${previous}${unit ?? ''} a year earlier`;
  return `Unchanged from ${previous}${unit ?? ''} a year earlier`;
}

function Sparkline({ cards }: { cards: EvidenceCard[] }) {
  const values = [...cards].reverse().map(card => Number(card.values.exact)).filter(Number.isFinite);
  if (values.length < 2) return <div className="concept-sparkline-empty">History will appear after sync</div>;
  const low = Math.min(...values);
  const high = Math.max(...values);
  const spread = high - low || 1;
  const points = values.map((value, index) => `${(index / (values.length - 1)) * 160},${42 - ((value - low) / spread) * 36}`).join(' ');
  return <svg className="concept-sparkline" viewBox="0 0 160 48" role="img" aria-label={`Trend over ${values.length} periods`}><polyline points={points} /></svg>;
}
