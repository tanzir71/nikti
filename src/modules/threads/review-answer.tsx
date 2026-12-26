import type { ChartSpec, GroundedAnswer } from '@contracts/index';
import { VerdictChip } from '@/ui';
import { SourceFigure } from './source-figure';
import { Cite } from './citations';

const headlines = {
  supported: 'The figures agree.',
  contradicted: 'The filing gives a different figure.',
  disputed: 'The figure agrees. The explanation is disputed.',
  unverified: 'A comparison is still open.',
} as const;

export function ReviewHeadline({ answer }: { answer: GroundedAnswer }) {
  const verdict = answer.cards
    .find(c => c.id.startsWith('ledger:statement:'))
    ?.id.split(':')[2];
  if (!verdict || !Object.hasOwn(headlines, verdict)) return null;
  const tone = verdict as keyof typeof headlines;
  const conflicting = answer.cards.some(c => c.id === 'ledger:conflict');
  return (
    <h2 className="turn-headline">
      <VerdictChip tone={tone} />
      {conflicting ? 'The filed figures need reconciliation.' : headlines[tone]}
    </h2>
  );
}

// Bridge totals and exact signs come from the reconciled Rust dataset.
// Keep every citation scoped to this turn, including repeated card IDs.
export function BridgeTable({
  chart,
  answer,
  onEvidence,
}: {
  chart: ChartSpec;
  answer: GroundedAnswer;
  onEvidence?: (id: string) => void;
}) {
  const series = chart.series.find(s => s.id === 'bridge');
  if (chart.kind !== 'waterfall' || !series?.points.length) return null;
  const cards = new Map(answer.cards.map(card => [card.id, card]));
  if (series.points.some(p => p.y == null || !p.cardId || !cards.has(p.cardId)))
    return null;
  return (
    <div className="turn-bridge">
      <table>
        <thead>
          <tr>
            <th scope="col">{chart.title}</th>
            <th scope="col" className="type-mono-meta">
              {chart.numberFormat.unit ?? 'Value'}
            </th>
          </tr>
        </thead>
        <tbody>
          {series.points.map(p => (
            <tr key={p.xOrdinal}>
              <th scope="row" dir="auto">
                {p.x}
              </th>
              <td>
                <SourceFigure
                  card={cards.get(p.cardId!)!}
                  onEvidence={onEvidence}
                >
                  {p.y}
                </SourceFigure>
                <Cite card={cards.get(p.cardId!)!} onEvidence={onEvidence} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
