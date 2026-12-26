import type { CurrencyComparison, DataLayer } from '@contracts/index';
import { CitationEvidence } from '@/features/evidence/citation-evidence';

interface CurrencyComparisonEvidenceProps { comparison: CurrencyComparison; layer: DataLayer }
export function CurrencyComparisonEvidence({ comparison, layer }: CurrencyComparisonEvidenceProps) {
  const { left, right, projection, notCheckedReason } = comparison;
  if (!projection) return <p role="status">Not checked: {notCheckedReason ?? 'Complete exchange-rate evidence is unavailable.'} Source selection is unavailable until this comparison can be checked.</p>;
  return <section aria-label="Currency comparison">
    <p>{projection.verdict} · Derived EUR amounts · scale 0</p>
    <dl className="currency-comparison-values">
      <div><dt>{left.sourceId} in EUR</dt><dd>{projection.leftEur}</dd></div>
      <div><dt>{right.sourceId} in EUR</dt><dd>{projection.rightEur}</dd></div>
      <div><dt>Delta in EUR (left minus right)</dt><dd>{projection.delta}</dd></div>
    </dl>
    <details><summary>FX methodology and {projection.citations.length} evidence records</summary>
      <p>{projection.methodology}</p>
      {projection.citations.map((citation, index) => <CitationEvidence key={`${citation.documentId}:${citation.backendRecordId}:${index}`} citation={citation} layer={layer} />)}
    </details>
  </section>;
}
