import { GlobalWorkerOptions, getDocument } from 'pdfjs-dist';

import type { PdfTextChunk } from '@contracts/index';

export { evidenceOverlayStyle } from './pdf-overlay';

GlobalWorkerOptions.workerSrc = new URL(
  'pdfjs-dist/build/pdf.worker.mjs',
  import.meta.url,
).toString();

export async function extractPdfText(bytes: Uint8Array) {
  const document = await getDocument({ data: bytes.slice() }).promise;
  const chunks: PdfTextChunk[] = [];
  for (let pageNumber = 1; pageNumber <= document.numPages; pageNumber += 1) {
    const page = await document.getPage(pageNumber);
    const viewport = page.getViewport({ scale: 1 });
    const content = await page.getTextContent();
    const text = content.items
      .map((item) => ('str' in item ? item.str : ''))
      .filter(Boolean)
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim();
    if (text) {
      chunks.push({
        page: pageNumber,
        text,
        bbox: { x1: 0, y1: 0, x2: viewport.width, y2: viewport.height },
      });
    }
  }
  return { pageCount: document.numPages, chunks };
}

export async function renderPdfPage(
  bytes: Uint8Array,
  pageNumber: number,
  canvas: HTMLCanvasElement,
  maximumWidth: number,
) {
  const document = await getDocument({ data: bytes.slice() }).promise;
  if (pageNumber < 1 || pageNumber > document.numPages) {
    throw new Error(`PDF page ${pageNumber} is unavailable.`);
  }
  const page = await document.getPage(pageNumber);
  const unitViewport = page.getViewport({ scale: 1 });
  const scale = Math.min(2, Math.max(0.25, maximumWidth / unitViewport.width));
  const viewport = page.getViewport({ scale });
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Canvas rendering is unavailable.');
  canvas.width = Math.ceil(viewport.width);
  canvas.height = Math.ceil(viewport.height);
  canvas.style.width = `${viewport.width}px`;
  canvas.style.height = `${viewport.height}px`;
  await page.render({ canvas, canvasContext: context, viewport }).promise;
  return {
    pageCount: document.numPages,
    renderedWidth: viewport.width,
    renderedHeight: viewport.height,
    sourceWidth: unitViewport.width,
    sourceHeight: unitViewport.height,
  };
}
