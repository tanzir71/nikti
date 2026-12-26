import type { Citation } from '@contracts/index';
import { CircleDashed } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { readEvidencePdf } from '@/lib/ipc';
import { evidenceOverlayStyle, renderPdfPage } from '@/lib/pdf';

export function EvidencePdfPreview({ citation }: { citation: Citation }) {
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
      .then((bytes) => renderPdfPage(new Uint8Array(bytes), citation.page, canvas, 276))
      .then((rendered) => {
        if (!active) return;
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
          <strong>Source page</strong>
          <span>Page {citation.page} · cited region outlined</span>
        </div>
        {status === 'loading' && <CircleDashed className="spin" aria-label="Loading source page" />}
      </header>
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
          <p>The source PDF is not cached on this device. Its citation pointer remains available.</p>
        )}
      </div>
    </section>
  );
}
