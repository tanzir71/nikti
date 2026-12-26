import type { GroundedAnswer, GroundedClaim } from '@contracts/index';
import { ShieldCheck, ShieldX } from 'lucide-react';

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
              {renderClaim(claim)}{' '}
              <span className="grounded-citations" aria-label="Evidence citations">
                {claim.cardIds.map((cardId) => (
                  <button type="button" key={cardId} onClick={() => onEvidence?.(cardId)}>
                    {cardId}
                  </button>
                ))}
              </span>
            </p>
          ))}
        </div>
      )}
      {answer.unsupported.length > 0 && (
        <div className="grounding-unsupported">
          <strong>Open questions</strong>
          <ul>
            {answer.unsupported.map((item) => <li key={item} dir="auto">{item}</li>)}
          </ul>
        </div>
      )}
      <div className="grounding-status">
        <span><ShieldCheck /> {answer.coverage.claimsAccepted} verified</span>
        {answer.coverage.claimsRejected > 0 && (
          <span className="rejected" title={answer.coverage.rejectionReasons.join('; ')}>
            <ShieldX /> {answer.coverage.claimsRejected} dropped
          </span>
        )}
        <span>{answer.coverage.cardsCited} of {answer.coverage.cardsOffered} cards cited</span>
      </div>
    </div>
  );
}

function renderClaim(claim: GroundedClaim) {
  return claim.text.replace(/\{(V\d+)\}/g, (placeholder, key: string) => (
    claim.figures[key] ?? placeholder
  ));
}
