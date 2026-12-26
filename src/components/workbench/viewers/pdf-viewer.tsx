import { ChevronLeft, ChevronRight, CircleDashed } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { readArtifactBytes } from '@/lib/ipc';
import { renderPdfPage } from '@/lib/pdf';

export function PdfArtifactViewer({ artifactId }: { artifactId: string }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [bytes, setBytes] = useState<Uint8Array | null>(null);
  const [page, setPage] = useState(1);
  const [pageCount, setPageCount] = useState(1);
  const [status, setStatus] = useState<'loading' | 'ready' | 'unavailable'>('loading');

  useEffect(() => {
    let active = true;
    setStatus('loading');
    setPage(1);
    readArtifactBytes(artifactId)
      .then((value) => {
        if (active) setBytes(new Uint8Array(value));
      })
      .catch(() => {
        if (active) setStatus('unavailable');
      });
    return () => { active = false; };
  }, [artifactId]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !bytes) return;
    let active = true;
    setStatus('loading');
    renderPdfPage(bytes, page, canvas, 520)
      .then((result) => {
        if (!active) return;
        setPageCount(result.pageCount);
        setStatus('ready');
      })
      .catch(() => {
        if (active) setStatus('unavailable');
      });
    return () => { active = false; };
  }, [bytes, page]);

  return (
    <section className="workbench-pdf-viewer" aria-label="PDF artifact preview">
      <header>
        <button type="button" disabled={page <= 1} onClick={() => setPage((value) => value - 1)} aria-label="Previous page"><ChevronLeft /></button>
        <span>Page {page} of {pageCount}</span>
        <button type="button" disabled={page >= pageCount} onClick={() => setPage((value) => value + 1)} aria-label="Next page"><ChevronRight /></button>
      </header>
      <div className={status}>
        {status === 'loading' && <CircleDashed className="spin" aria-label="Rendering PDF page" />}
        <canvas ref={canvasRef} />
        {status === 'unavailable' && <p>The local PDF preview could not be rendered.</p>}
      </div>
    </section>
  );
}
