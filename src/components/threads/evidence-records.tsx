import { SourceFigure } from '@/modules/threads/source-figure';
import { Cite } from '@/modules/threads/citations';
import type { EvidenceCard } from '@contracts/index';
import {
  evidenceLabel,
  evidenceRows,
  evidenceSummary,
  exactEvidenceValue,
} from './evidence-data';

interface EvidenceRecordsProps {
  cards: EvidenceCard[];
  onEvidence?: (cardId: string) => void;
}

export function EvidenceRecords({ cards, onEvidence }: EvidenceRecordsProps) {
  if (cards.length === 0) return null;
  const { rows, periods, other } = evidenceRows(cards);
  const entities = new Set(rows.map(row => row.entity));
  const units = new Set(rows.map(row => row.unit));
  const commonUnit = units.size === 1 ? [...units][0] : null;
  return (
    <section className="evidence-records" aria-label="Available source records">
      <header>
        <strong>
          {entities.size === 1 ? rows[0].entity : 'Available source records'}
        </strong>
        <span>Values as reported{commonUnit && ` · ${commonUnit}`}</span>
      </header>
      {rows.length > 0 && (
        <div
          className="evidence-records-scroll"
          tabIndex={0}
          aria-label="Reported values by period"
        >
          <table>
            <caption className="sr-only">
              Exact reported values and their evidence references
            </caption>
            <thead>
              <tr>
                <th scope="col">Metric</th>
                {periods.map(period => (
                  <th scope="col" key={period}>
                    {period}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map(row => {
                const label = evidenceLabel(row.metric);
                return (
                  <tr key={row.key}>
                    <th scope="row" title={row.metric} dir="auto">
                      <strong>{label.name}</strong>
                      {entities.size > 1 && <small>{row.entity}</small>}
                      {label.context && <small>{label.context}</small>}
                      {units.size > 1 && (
                        <small>Unit: {row.unit ?? 'Not specified'}</small>
                      )}
                    </th>
                    {periods.map(period => {
                      const card = row.cells.get(period);
                      return (
                        <td key={period}>
                          {card ? (
                            <div>
                              <SourceFigure
                                card={card}
                                className="evidence-exact-value"
                                onEvidence={onEvidence}
                              >
                                {exactEvidenceValue(card)}
                              </SourceFigure>
                              <Cite card={card} onEvidence={onEvidence} />
                            </div>
                          ) : (
                            <span
                              className="evidence-not-returned"
                              title="This observation was not included in the retrieved records"
                            >
                              Not returned
                            </span>
                          )}
                        </td>
                      );
                    })}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      {other.length > 0 && (
        <ul className="evidence-record-excerpts">
          {other.map(card => (
            <li key={card.id}>
              <Cite card={card} onEvidence={onEvidence} />
              <div>
                <strong dir="auto">{card.label}</strong>
                <p dir="auto">{evidenceSummary(card)}</p>
              </div>
            </li>
          ))}
        </ul>
      )}
      <details className="response-details evidence-record-details">
        <summary>Source details · {cards.length} records</summary>
        <ul>
          {cards.map(card => (
            <li key={card.id}>
              <Cite card={card} onEvidence={onEvidence} />
              <div>
                <span dir="auto">{card.label}</span>
                <small>
                  {sourceName(card)} · checked {card.asOf.slice(0, 10)}
                </small>
              </div>
            </li>
          ))}
        </ul>
      </details>
    </section>
  );
}

function sourceName(card: EvidenceCard) {
  if (card.sourceKind === 'local_document') return 'Local document';
  if (card.sourceKind === 'public_dataset') return 'Public dataset';
  return 'Calculated from source records';
}
