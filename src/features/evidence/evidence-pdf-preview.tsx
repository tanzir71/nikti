import { CircleDashed } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { Citation } from '@contracts/index';
import { readEvidencePdf } from '@/lib/ipc';
import { evidenceOverlayStyle, renderPdfPage } from '@/lib/pdf';
import { OriginalDocument } from './original-document';

export function EvidencePdfPreview({ citation }: { citation: Citation }) {
  return <PdfPage key={`${citation.documentId}:${citation.page}`} citation={citation} />;
}

function PdfPage({ citation }: { citation: Citation }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [dimensions, setDimensions] = useState<Awaited<ReturnType<typeof renderPdfPage>> | null>(null);
  const [status, setStatus] = useState<'loading' | 'ready' | 'unavailable'>('loading');

  useEffect(() => {
    let active = true;
    const canvas = canvasRef.current;
    if (!canvas) return;

    setStatus('loading');
    setDimensions(null);
    readEvidencePdf(citation.documentId)
      .then((bytes) => active ? renderPdfPage(new Uint8Array(bytes), citation.page, canvas, 276) : null)
      .then((rendered) => {
        if (!active || !rendered) return;
        setDimensions(rendered);
        setStatus('ready');
      })
      .catch(() => {
        if (active) setStatus('unavailable');
      });

    return () => {
      active = false;
    };
  }, [citation.documentId, citation.page]);

  return (
    <section className="evidence-pdf-preview" aria-label={`Document page ${citation.page}`}>
      <header>
        <div>
          <strong>{citation.documentId.startsWith('local-docx:') ? 'DOCX text view' : 'Source page'}</strong>
          <span>Page {citation.page} · cited region outlined</span>
        </div>
        {status === 'loading' && <CircleDashed className="spin" aria-label="Loading source page" />}
      </header>
      {citation.documentId.startsWith('local-docx:') && <OriginalDocument citation={citation} />}
      <div className={`evidence-pdf-canvas ${status}`}>
        <canvas ref={canvasRef} />
        {dimensions && (
          <span
            className="evidence-pdf-overlay"
            style={evidenceOverlayStyle(citation.bbox, dimensions)}
            aria-hidden="true"
          />
        )}
        {status === 'unavailable' && (
          <p>
            This evidence view is unavailable or its stored content failed validation. Its document, record, page, and rectangle pointer remain available above.
          </p>
        )}
      </div>
    </section>
  );
}
