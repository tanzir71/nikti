import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { importLocalPdf } from '@/lib/ipc';
import { extractPdfText } from '@/lib/pdf';
import { NewThreadScreen } from './new-thread-screen';

vi.mock('@/lib/ipc', async (original) => ({
  ...await original<typeof import('@/lib/ipc')>(),
  isDesktopRuntime: () => true,
  onIndexProgress: vi.fn(async () => () => {}),
  importManualPortfolioEntities: vi.fn(async () => [{ id: 'alpha', name: 'Alpha' }]),
  importLocalPdf: vi.fn(async () => ({ documentId: 'local-docx:source', companyId: 'alpha', pageCount: 1,
    chunksIndexed: 1, modelEdgesQueued: 0, relationshipExtractionMessage: 'DOCX text view; original layout is not reproduced. Claim extraction not checked: inference is disabled.' })),
}));
vi.mock('@/lib/pdf', () => ({ extractPdfText: vi.fn() }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it('sends DOCX original bytes to native extraction and displays its limitations', async () => {
  render(<NewThreadScreen onCreate={vi.fn()} onCancel={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(/Manual company list/u), { target: { value: 'Alpha' } });
  fireEvent.click(screen.getByRole('button', { name: 'Add entities' }));
  const input = await screen.findByLabelText(/Local evidence PDFs or DOCX/u);
  const bytes = Uint8Array.from([80, 75, 3, 4]);
  const file = new File([bytes], 'memo.docx');
  Object.defineProperty(file, 'arrayBuffer', { value: async () => bytes.buffer });
  fireEvent.change(input, { target: { files: [file] } });
  await waitFor(() => expect(importLocalPdf).toHaveBeenCalledWith('memo.docx', 'alpha', [80, 75, 3, 4], 0, []));
  expect(extractPdfText).not.toHaveBeenCalled();
  expect(await screen.findByText(/1 text-view pages · 1 text sections indexed/u)).toBeTruthy();
  expect(screen.getByText(/Claim extraction not checked: inference is disabled/u)).toBeTruthy();
});
