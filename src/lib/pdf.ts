import {
  GlobalWorkerOptions,
  getDocument,
  Util,
  type PDFDocumentProxy,
  type PDFPageProxy,
} from 'pdfjs-dist';

import { excerptRegions, type TextRun } from './pdf-excerpt';
import type { PdfTextChunk } from '@contracts/index';

export { evidenceOverlayStyle } from './pdf-overlay';

GlobalWorkerOptions.workerSrc = new URL(
  'pdfjs-dist/build/pdf.worker.mjs',
  import.meta.url,
).toString();

export function loadLocalPdf(bytes: Uint8Array) {
  return getDocument({
    data: bytes,
    useWorkerFetch: false,
    isEvalSupported: false,
  });
}

export async function extractPdfText(bytes: Uint8Array) {
  const task = loadLocalPdf(bytes.slice());
  try {
    const document = await task.promise;
    const chunks: PdfTextChunk[] = [];
    for (let pageNumber = 1; pageNumber <= document.numPages; pageNumber += 1) {
      const page = await document.getPage(pageNumber);
      const viewport = page.getViewport({ scale: 1 });
      const content = await page.getTextContent();
      const text = content.items
        .map(item => ('str' in item ? item.str : ''))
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
  } finally {
    await task.destroy();
  }
}

export async function renderPdfPage(
  bytes: Uint8Array,
  pageNumber: number,
  canvas: HTMLCanvasElement,
  maximumWidth: number,
) {
  const task = loadLocalPdf(bytes.slice());
  try {
    return await renderOpenPdfPage(
      await task.promise,
      pageNumber,
      canvas,
      maximumWidth,
    );
  } finally {
    await task.destroy();
  }
}

async function locateExcerpt(
  page: PDFPageProxy,
  excerpt?: string,
  figure?: string,
) {
  const { items } = await page.getTextContent();
  const viewport = page.getViewport({ scale: 1 });
  const runs: TextRun[] = [];
  for (const item of items) {
    if (!('str' in item)) continue;
    const [a, b, , , x, y] = Util.transform(viewport.transform, item.transform);
    const horizontal =
      a > 0 && Math.abs(b) <= 0.01 && item.width > 0 && item.height > 0;
    runs.push({
      text: item.str,
      bounds: horizontal
        ? {
            x1: x,
            y1: y - item.height,
            x2: x + item.width,
            y2: y + item.height * 0.2,
          }
        : undefined,
    });
  }
  return excerptRegions(runs, excerpt, figure);
}

export async function renderOpenPdfPage(
  document: PDFDocumentProxy,
  pageNumber: number,
  canvas: HTMLCanvasElement,
  maximumWidth: number,
  excerpt?: string,
  signal?: AbortSignal,
  figure?: string,
) {
  if (pageNumber < 1 || pageNumber > document.numPages) {
    throw new Error(`PDF page ${pageNumber} is unavailable.`);
  }
  const page = await document.getPage(pageNumber);
  signal?.throwIfAborted();
  const unitViewport = page.getViewport({ scale: 1 });
  const scale = Math.min(2, Math.max(0.01, maximumWidth / unitViewport.width));
  const viewport = page.getViewport({ scale });
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Canvas rendering is unavailable.');
  canvas.width = Math.ceil(viewport.width);
  canvas.height = Math.ceil(viewport.height);
  canvas.style.width = `${viewport.width}px`;
  canvas.style.height = `${viewport.height}px`;
  const rendering = page.render({ canvas, canvasContext: context, viewport });
  const stop = () => rendering.cancel();
  signal?.addEventListener('abort', stop);
  try {
    await rendering.promise;
  } finally {
    signal?.removeEventListener('abort', stop);
  }
  signal?.throwIfAborted();
  return {
    excerptBounds:
      excerpt || figure
        ? await locateExcerpt(page, excerpt, figure).catch(() => [])
        : [],
    pageCount: document.numPages,
    renderedWidth: viewport.width,
    renderedHeight: viewport.height,
    sourceWidth: unitViewport.width,
    sourceHeight: unitViewport.height,
  };
}
