import type { Citation } from '@contracts/index';
import { CircleDashed } from 'lucide-react';
import {
  createContext,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from 'react';

import { acquirePdf, PdfDocuments } from './pdf-documents';
import { isPageRegion } from '@/lib/pdf-overlay';
import { readEvidencePdf } from '@/lib/ipc';
import {
  evidenceOverlayStyle,
  loadLocalPdf,
  renderOpenPdfPage,
} from '@/lib/pdf';

type OpenPdf = ReturnType<typeof loadLocalPdf>;
const PdfSource = createContext<{ id: string; pdf: OpenPdf['promise'] } | null>(
  null,
);

function openSource(id: string) {
  let closed = false;
  let task: OpenPdf | undefined;
  const pdf = readEvidencePdf(id).then(bytes => {
    if (closed) throw new Error('Reader closed');
    task = loadLocalPdf(new Uint8Array(bytes));
    return task.promise;
  });
  void pdf.catch(() => undefined);
  return {
    pdf,
    close() {
      closed = true;
      void task?.destroy().catch(() => undefined);
    },
  };
}

// A reader can display a page and several thumbnails of the same file.
// Limit the shared document lifetime to this reader.
export function EvidencePdfSource({
  id,
  children,
}: {
  id: string;
  children: ReactNode;
}) {
  const [source, setSource] = useState<{
    id: string;
    pdf: OpenPdf['promise'];
  }>();
  useEffect(() => {
    const source = openSource(id);
    setSource({ id, pdf: source.pdf });
    return source.close;
  }, [id]);
  if (!source || source.id !== id)
    return <p role="status">Opening document…</p>;
  return <PdfSource.Provider value={source}>{children}</PdfSource.Provider>;
}

export function EvidencePdfPreview({
  citation,
  thumbnail = false,
  width = 276,
  excerpt,
  figure,
  reveal = false,
  onOpenPage,
}: {
  citation: Citation;
  thumbnail?: boolean;
  width?: number;
  excerpt?: string;
  figure?: string;
  reveal?: boolean;
  onOpenPage?: () => void;
}) {
  const source = useContext(PdfSource);
  const documents = useContext(PdfDocuments);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [dimensions, setDimensions] = useState<Awaited<
    ReturnType<typeof renderOpenPdfPage>
  > | null>(null);
  const [status, setStatus] = useState<'loading' | 'ready' | 'unavailable'>(
    'loading',
  );

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const abort = new AbortController();
    setStatus('loading');
    setDimensions(null);
    const id = citation.documentId;
    const request =
      source?.id === id
        ? { pdf: source.pdf, release: undefined }
        : acquirePdf(documents, id, () => openSource(id));
    void request.pdf
      .then(document =>
        renderOpenPdfPage(
          document,
          citation.page,
          canvas,
          thumbnail ? 84 : width,
          excerpt,
          abort.signal,
          figure,
        ),
      )
      .then(rendered => {
        if (abort.signal.aborted) return;
        setDimensions(rendered);
        setStatus('ready');
      })
      .catch(() => {
        if (!abort.signal.aborted) setStatus('unavailable');
      })
      .finally(request.release);
    return () => {
      abort.abort();
      request.release?.();
    };
  }, [
    source,
    documents,
    citation.documentId,
    citation.page,
    thumbnail,
    width,
    excerpt,
    figure,
  ]);

  const { x1, x2, y1, y2 } = citation.bbox;
  useEffect(() => {
    if (!reveal || !dimensions) return;
    // Only move the reader's document viewport. Keep its sidebar and the
    // surrounding shell in place when switching between citations.
    const canvas = canvasRef.current;
    const reader = canvas?.closest<HTMLElement>('[data-pdf-reader]');
    if (!reader) return;
    const first = canvas?.parentElement?.querySelector('.evidence-pdf-overlay');
    if (!first) {
      reader.scrollTop = 0;
      return;
    }
    const bounds = first.getBoundingClientRect();
    const viewport = reader.getBoundingClientRect();
    reader.scrollTop += bounds.top - viewport.top - reader.clientHeight / 3;
    reader.scrollLeft +=
      bounds.left + bounds.width / 2 - viewport.left - reader.clientWidth / 2;
  }, [dimensions, reveal, x1, x2, y1, y2]);

  // Exact source coordinates, especially OCR spans, take precedence over
  // a second text match. A page pointer alone never paints a rectangle.
  const regions = !dimensions
    ? []
    : isPageRegion(citation.bbox, dimensions)
      ? [citation.bbox]
      : dimensions.excerptBounds.filter(box => isPageRegion(box, dimensions));
  return (
    <section
      className="evidence-pdf-preview"
      aria-label={`Document page ${citation.page}`}
    >
      <header>
        <div>
          <strong>Source page</strong>
          <span>
            Page {citation.page}
            {regions.length > 0 && ' · cited region outlined'}
          </span>
        </div>
        {status === 'loading' && (
          <CircleDashed className="spin" aria-label="Loading source page" />
        )}
      </header>
      {reveal &&
        status === 'ready' &&
        !regions.length &&
        (excerpt || figure) && (
          <p className="reader-location-note" role="status">
            Cited page only. The exact passage could not be located.
          </p>
        )}
      <div className={`evidence-pdf-canvas ${status}`}>
        <canvas ref={canvasRef} />
        {dimensions &&
          regions.map((region, index) => (
            <span
              key={index}
              className="evidence-pdf-overlay"
              style={evidenceOverlayStyle(region, dimensions)}
              aria-hidden="true"
            />
          ))}
        {thumbnail && onOpenPage && status === 'ready' && (
          <button
            type="button"
            className="source-page-link"
            title={'Open page ' + citation.page + ' in Library'}
            aria-label={'Open page ' + citation.page + ' in Library'}
            onClick={onOpenPage}
          />
        )}
        {status === 'unavailable' && (
          <p>
            The source PDF is not cached on this device. Its citation pointer
            remains available.
          </p>
        )}
      </div>
    </section>
  );
}
