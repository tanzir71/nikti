import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import type { Citation } from '@contracts/index';
import { citationDetails } from '@/lib/ipc';
import { CitationEvidence } from './citation-evidence';

vi.mock('@/lib/ipc', async (original) => ({
  ...await original<typeof import('@/lib/ipc')>(),
  citationDetails: vi.fn(),
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it('shows CSV evidence as a retained record rather than a PDF page', async () => {
  vi.mocked(citationDetails).mockResolvedValue({
    sourceText: 'Amount,Note\r\n1.00,exact\r\n',
    sourceUrl: null,
    sourceId: null,
    contentHash: 'sha256:source',
    pdfAvailable: false,
    previewNote: 'Analyst CSV input: values have not been checked.',
    originalFilename: null,
  });
  const citation = {
    documentId: 'analyst-csv:source',
    backendRecordId: 'analyst-csv:source:record:1',
    page: 1,
    bbox: { x1: 0, y1: 0, x2: 0, y2: 0 },
    recordAsOf: '2026-09-30T00:00:00Z',
  } as Citation;
  render(<CitationEvidence citation={citation} layer="portfolio" />);
  fireEvent.click(screen.getByText(/record 1/u));
  expect(await screen.findByText(/Amount,Note/u)).toBeTruthy();
  expect(screen.getByText(/have not been checked/u)).toBeTruthy();
  expect(screen.queryByText(/No PDF or public URL/u)).toBeNull();
});
