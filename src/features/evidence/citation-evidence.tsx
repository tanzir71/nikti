import { lazy, Suspense, useEffect, useState } from 'react';
import type { Citation, CitationDetails, DataLayer } from '@contracts/index';
import { openUrl } from '@/lib/external';
import { citationDetails } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';
const EvidencePdfPreview = lazy(async () => ({
  default: (await import('./evidence-pdf-preview')).EvidencePdfPreview,
}));

interface CitationEvidenceProps {
  citation: Citation;
  layer: DataLayer;
}
export function CitationEvidence({ citation, layer }: CitationEvidenceProps) {
  const [open, setOpen] = useState(false);
  const [details, setDetails] = useState<CitationDetails | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setDetails(null);
    setError(null);
    if (open)
      void citationDetails(citation, layer)
        .then(value => {
          if (active) setDetails(value);
        })
        .catch((error: unknown) => {
          if (active) setError(errorMessage(error));
        });
    return () => {
      active = false;
    };
  }, [citation, layer, open]);
  const isDataset = citation.documentId.startsWith('analyst-csv:');
  return (
    <details onToggle={event => setOpen(event.currentTarget.open)}>
      <summary>
        {citation.documentId} · {isDataset ? 'record' : 'page'} {citation.page}
      </summary>
      <p>
        Record {citation.backendRecordId} · as of {citation.recordAsOf}
      </p>
      <p>
        Region [{citation.bbox.x1}, {citation.bbox.y1}, {citation.bbox.x2},{' '}
        {citation.bbox.y2}]
      </p>
      {error && <p role="alert">Evidence preview unavailable: {error}</p>}
      {details && (
        <>
          <p>
            {details.sourceId ?? 'Imported document'} · SHA-256{' '}
            {details.contentHash}
          </p>
          {details.previewNote && <p>{details.previewNote}</p>}
          {details.sourceText && (
            <pre className="citation-source-text">{details.sourceText}</pre>
          )}
          {details.sourceUrl && (
            <p>
              <button
                className="external-link"
                type="button"
                role="link"
                title={details.sourceUrl}
                onClick={() => void openUrl(details.sourceUrl!)}
              >
                Open original public source
              </button>
            </p>
          )}
          {open && details.pdfAvailable && (
            <Suspense fallback={<p>Loading source page…</p>}>
              <EvidencePdfPreview citation={citation} />
            </Suspense>
          )}
          {!details.sourceText &&
            !details.pdfAvailable &&
            !details.sourceUrl && (
              <p>
                No PDF or public URL is cached for this record. Its original
                citation remains available above.
              </p>
            )}
        </>
      )}
    </details>
  );
}
