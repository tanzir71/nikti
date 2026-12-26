import { BookOpenCheck, Check, FileSearch, X } from 'lucide-react';
import type { EdgeReviewOutcome, ModelEdgeReview } from '@contracts/index';

export function ModelEdgeReviewQueue({
  reviews,
  reviewingKey,
  onReview,
}: {
  reviews: ModelEdgeReview[];
  reviewingKey: string | null;
  onReview: (reviewKey: string, outcome: EdgeReviewOutcome) => void;
}) {
  return (
    <section className="panel model-edge-review-panel" aria-labelledby="model-edge-review-title">
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Relationship review</span>
          <h2 id="model-edge-review-title">
            {reviews.length} model-extracted {reviews.length === 1 ? 'edge' : 'edges'} need review
          </h2>
        </div>
        <span className="phase-pill"><BookOpenCheck /> Verbatim required</span>
      </div>
      <div className="model-edge-review-list">
        {reviews.map((review) => {
          const busy = reviewingKey === review.reviewKey;
          return (
            <article key={review.reviewKey}>
              <div className="model-edge-review-heading">
                <div>
                  <strong>{review.sourceName} → {review.targetName}</strong>
                  <span>
                    {review.kind.replaceAll('_', ' ')}
                    {review.period ? ` · ${review.period}` : ''}
                    {review.value ? ` · ${review.value}${review.unit ? ` ${review.unit}` : ''}` : ''}
                  </span>
                </div>
                <small>{Math.round(review.confidence * 100)}% extraction confidence</small>
              </div>
              <blockquote>{review.verbatim}</blockquote>
              <div className="model-edge-review-footer">
                <span>
                  <FileSearch /> {review.citation.documentId} · page {review.citation.page} ·{' '}
                  {review.citation.backendRecordId}
                </span>
                <div>
                  <button
                    type="button"
                    className="edge-reject-button"
                    disabled={busy}
                    onClick={() => onReview(review.reviewKey, 'rejected')}
                  >
                    <X /> Reject
                  </button>
                  <button
                    type="button"
                    className="edge-confirm-button"
                    disabled={busy}
                    onClick={() => onReview(review.reviewKey, 'confirmed')}
                  >
                    <Check /> {busy ? 'Saving…' : 'Confirm edge'}
                  </button>
                </div>
              </div>
            </article>
          );
        })}
      </div>
    </section>
  );
}
