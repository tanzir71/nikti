import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { SourceAssetsBrowser } from './source-assets-browser';
import * as ipc from '@/lib/ipc';
vi.mock('@/lib/ipc', () => ({ getSourceAssetsPage: vi.fn(), getPublicationDocument: vi.fn(), getPublicationPreview: vi.fn(), fetchPublication: vi.fn(), exportPublication: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
beforeEach(() => {
  vi.mocked(ipc.getSourceAssetsPage).mockImplementation(async (kind, _query, _publisher, _topic, offset = 0) => ({ offset, total: 60, publishers: [{ id: 'official-register', label: 'Official register' }], topics: ['health'], items: [{ id: 'exact-document', kind, title: 'Recorded content', issuer: 'official-register', updatedAt: null, officialUrl: 'https://www.moh.gov.sa/report.pdf', preview: ['Exact 1.2300'] }] }));
  vi.mocked(ipc.getPublicationPreview).mockResolvedValue({ documentId: 'exact-document', offset: 0, total: 1, passages: [{ page: 34, text: 'Exact 1.2300', anchor: 'Page 34', snapshotSha256: 'recorded-hash' }] });
  vi.mocked(ipc.getPublicationDocument).mockResolvedValue({id:'exact-document',documentId:'exact-document',publisherId:'official-register',publisher:'Official register',title:'Recorded content',language:'ar',format:'docx',url:'https://www.moh.gov.sa/report.pdf',kind:'publication',topics:[],period:null,versionDate:null,error:null,local:true});
});
it('keeps publisher, topic and search filters in paginated register requests', async () => {
  render(<SourceAssetsBrowser kind="registers" revision={0} externalSearch="licences" onClose={vi.fn()} />);
  await screen.findByText('Recorded content');
  fireEvent.click(screen.getByRole('button', { name: 'Next' }));
  await waitFor(() => expect(ipc.getSourceAssetsPage).toHaveBeenLastCalledWith('registers', 'licences', null, null, 50));
  fireEvent.change(screen.getByRole('combobox', { name: 'Stored content publisher' }), { target: { value: 'official-register' } });
  await waitFor(() => expect(ipc.getSourceAssetsPage).toHaveBeenLastCalledWith('registers', 'licences', 'official-register', null, 0));
  fireEvent.change(screen.getByRole('combobox', { name: 'Register topic' }), { target: { value: 'health' } });
  await waitFor(() => expect(ipc.getSourceAssetsPage).toHaveBeenLastCalledWith('registers', 'licences', 'official-register', 'health', 0));
});
it('opens local documents with citations and hands off the exact document ID', async () => {
  const use = vi.fn();
  render(<SourceAssetsBrowser kind="documents" revision={0} onClose={vi.fn()} onUse={use} />);
  fireEvent.click(await screen.findByRole('button', { name: /Recorded content/ }));
  await screen.findByText('Exact 1.2300');
  expect(screen.getByText(/Page 34/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Use in a question' }));
  expect(use).toHaveBeenCalledWith({ kind: 'document', documentId: 'exact-document', title: 'Recorded content' });
  expect(ipc.fetchPublication).not.toHaveBeenCalled();
  expect(ipc.getPublicationDocument).toHaveBeenCalledWith('exact-document');
});
