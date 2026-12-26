import { createContext, type ReactNode, useState } from 'react';
import type { PDFDocumentProxy } from 'pdfjs-dist';

type Reader = {
  pdf: Promise<PDFDocumentProxy>;
  close: () => void;
};

type Documents = Map<string, Reader & { users: number }>;

// Workbench thumbnails can share an in-flight read, never a global cache.
// A finished canvas keeps its pixels without retaining any PDF worker.
export function acquirePdf(
  documents: Documents | null,
  id: string,
  load: () => Reader,
) {
  let entry = documents?.get(id);
  if (!entry) {
    entry = { ...load(), users: 0 };
    documents?.set(id, entry);
  }
  const current = entry;
  current.users += 1;
  let released = false;
  return {
    pdf: current.pdf,
    release: () => {
      if (released) return;
      released = true;
      current.users -= 1;
      if (!current.users) {
        documents?.delete(id);
        current.close();
      }
    },
  };
}

export const PdfDocuments = createContext<Documents | null>(null);

export function PdfDocumentScope({ children }: { children: ReactNode }) {
  const [documents] = useState<Documents>(() => new Map());
  return (
    <PdfDocuments.Provider value={documents}>{children}</PdfDocuments.Provider>
  );
}
