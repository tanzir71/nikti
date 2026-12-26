import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import type { Citation } from '@contracts/index';
import { saveOriginalEvidence } from '@/lib/ipc';
import { EvidencePdfPreview } from './evidence-pdf-preview';

vi.mock('@/lib/ipc', async (original) => ({
  ...await original<typeof import('@/lib/ipc')>(),
  readEvidencePdf: vi.fn(async () => [37, 80, 68, 70]),
  citationDetails: vi.fn(async () => ({ sourceUrl: null, sourceId: null, contentHash: 'sha256:original', pdfAvailable: true,
    previewNote: 'DOCX text view; highlighted regions refer to reflowed text, not the original Word layout.', originalFilename: 'original-memo.docx' })),
  saveOriginalEvidence: vi.fn(),
}));
vi.mock('@/lib/pdf', () => ({ renderPdfPage: vi.fn(async () => ({ renderedWidth: 276, renderedHeight: 390, sourceWidth: 595, sourceHeight: 842 })), evidenceOverlayStyle: () => ({}) }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it('labels the DOCX view even when opened directly and surfaces original hash failure', async () => {
  const citation: Citation = { documentId: 'local-docx:source', backendRecordId: 'local:original', page: 1,
    bbox: { x1: 40, y1: 60, x2: 550, y2: 80 }, recordAsOf: '2026-09-09T00:00:00Z' };
  vi.mocked(saveOriginalEvidence).mockRejectedValueOnce(new Error('Original DOCX content hash no longer matches its indexed evidence'));
  render(<EvidencePdfPreview citation={citation} />);
  expect(screen.getByText('DOCX text view')).toBeTruthy();
  expect(await screen.findByText(/highlighted regions refer to reflowed text/u)).toBeTruthy();
  const button = screen.getByRole('button', { name: 'Save original DOCX' });
  await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(button);
  await waitFor(() => expect(saveOriginalEvidence).toHaveBeenCalledWith(citation.documentId));
  expect(await screen.findByRole('status')).toHaveTextContent('Original DOCX content hash no longer matches');
});
