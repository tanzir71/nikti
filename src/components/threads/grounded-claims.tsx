import type { GroundedAnswer, GroundedClaim } from '@contracts/index';
import { SourceFigure } from '@/modules/threads/source-figure';
import { Cite } from '@/modules/threads/citations';

interface GroundedClaimsProps {
  answer: GroundedAnswer;
  onEvidence?: (cardId: string) => void;
}

export function GroundedClaims({ answer, onEvidence }: GroundedClaimsProps) {
  return (
    <div className="grounded-answer">
      {answer.claims.length > 0 && (
        <div className="grounded-claims">
          {answer.claims.map((claim, index) => (
            <p key={`${claim.cardIds.join('-')}-${index}`} dir="auto">
              <span>{renderClaim(claim, answer, onEvidence)}</span>
              <span
                className="grounded-citations"
                aria-label="Evidence citations"
              >
                {claim.cardIds.map(cardId => {
                  const card = answer.cards.find(item => item.id === cardId);
                  return (
                    card && (
                      <Cite key={cardId} card={card} onEvidence={onEvidence} />
                    )
                  );
                })}
              </span>
            </p>
          ))}
        </div>
      )}
    </div>
  );
}

function renderClaim(
  claim: GroundedClaim,
  answer: GroundedAnswer,
  onEvidence: GroundedClaimsProps['onEvidence'],
) {
  const records = answer.cards.filter(card => claim.cardIds.includes(card.id));
  // Only turn a verified placeholder into a link when it has one witness.
  // The reporting period (V3) is shared by both sides of a ledger comparison.
  if (!records.some(card => card.id.startsWith('ledger:'))) {
    return claim.text.replace(
      /\{([VD]\d+)\}/g,
      (placeholder, key: string) => claim.figures[key] ?? placeholder,
    );
  }
  return claim.text.split(/(\{[VD]\d+\})/g).map((part, index) => {
    if (index % 2 === 0) return part;
    const key = part.slice(1, -1);
    const value = claim.figures[key];
    if (!value || key === 'V3') return value ?? part;
    const matches = records.filter(card => card.values[key] === value);
    if (matches.length !== 1) return value;
    return (
      <SourceFigure key={index} card={matches[0]} onEvidence={onEvidence}>
        {value}
      </SourceFigure>
    );
  });
}
