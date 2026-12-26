import type { ArtifactSummary } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { DocumentCard } from './document-card';

const ipc = vi.hoisted(() => ({
  getDocumentInfo: vi.fn(),
  getArtifactPreview: vi.fn(async () => [137, 80, 78, 71]),
  reviseDocument: vi.fn(),
}));

vi.mock('@/lib/ipc', () => ipc);

const artifact: ArtifactSummary = {
  id: 'artifact-1', messageId: 'message-1', skillId: 'investment_memo', kind: 'pdf',
  title: 'ACME investment memo', byteLen: 1024, gaps: [], createdAt: '2026-10-04T00:00:00Z',
};

describe('DocumentCard', () => {
  it('shows verification metadata and exports from the persisted document', async () => {
    ipc.getDocumentInfo.mockResolvedValue({
      artifactId: artifact.id, template: 'investment_memo', version: 2, fingerprint: 'abc',
      options: { paper: 'a4', language: 'en', deckTheme: 'light', classification: 'INTERNAL', includeAppendix: true, sample: false, depth: 'standard', entityId: null, peers: [], periodStart: null, periodEnd: null },
      citationCount: 8, claimsDropped: 0, openQuestions: 2, pageCount: 6,
      compositionNotes: [], sections: [], versions: [],
    });
    ipc.reviseDocument.mockResolvedValue({ id: 'artifact-2' });
    const onOpen = vi.fn();
    render(<DocumentCard artifact={artifact} onOpen={onOpen} />);
    await screen.findByText('Investment Memo · v2');
    expect(screen.getByText('6 pages · 8 citations · 0 dropped · 2 open questions')).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Export document'), { target: { value: 'docx' } });
    await waitFor(() => expect(ipc.reviseDocument).toHaveBeenCalledWith(artifact.id, { change: 'export', kind: 'docx' }));
    expect(onOpen).toHaveBeenCalledWith('artifact-2');
  });
});
