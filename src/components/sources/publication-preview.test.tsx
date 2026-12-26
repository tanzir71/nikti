import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PublicationPreview } from './publication-preview';
import * as ipc from '@/lib/ipc';
import * as dialog from '@tauri-apps/plugin-dialog';

vi.mock('@/lib/ipc', () => ({ getPublicationPreview: vi.fn(), getPublicationDocument: vi.fn(), importPublicationFile: vi.fn(), fetchPublication: vi.fn(), exportPublication: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null), save: vi.fn(async () => null) }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
const publication: ipc.Publication = { id: 'gov:moh:publication', publisherId: 'moh', publisher: 'Ministry of Health', title: 'Official report', language: 'en', kind: 'publication', url: 'https://www.moh.gov.sa/report.pdf', format: 'pdf', topics: ['health'], period: '2025', versionDate: '2026-01-01', documentId: 'library:exact:abc', error: null, local: true };
beforeEach(() => { vi.mocked(ipc.getPublicationPreview).mockImplementation(async (documentId, offset = 0) => ({ documentId, offset, total: 12, passages: [{ page: offset + 1, text: 'TEST FIXTURE: exact 1.2300', anchor: 'Section ' + (offset + 1), snapshotSha256: 'fixture-hash' }] })); });
describe('Publication preview', () => {
  it('keeps a newly loaded preview when the list confirms the same new document version', async () => {
    vi.mocked(ipc.fetchPublication).mockResolvedValue('library:new:exact');
    const use=vi.fn();
    const view=render(<PublicationPreview publication={publication} offline={false} onBack={vi.fn()} onChanged={vi.fn()} onUse={use} />);
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    fireEvent.click(screen.getByRole('button',{name:'Refresh copy'}));
    await waitFor(()=>expect(ipc.getPublicationPreview).toHaveBeenLastCalledWith('library:new:exact',0));
    await waitFor(()=>expect(screen.getByRole('button',{name:'Use in a question'})).toBeEnabled());
    view.rerender(<PublicationPreview publication={{...publication,documentId:'library:new:exact'}} offline={false} onBack={vi.fn()} onChanged={vi.fn()} onUse={use} />);
    expect(screen.getByText('TEST FIXTURE: exact 1.2300')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button',{name:'Use in a question'}));
    expect(use).toHaveBeenCalledWith({kind:'document',documentId:'library:new:exact',title:publication.title});
  });
  it('offers browser import rather than an unsupported automatic request for the CMA register', () => {
    render(<PublicationPreview publication={{...publication,id:'register:cma_registered_accounting_firms',kind:'register',format:'html',documentId:null,local:false}} offline={false} onBack={vi.fn()} onChanged={vi.fn()} />);
    expect(screen.queryByRole('button',{name:'Download and preview'})).not.toBeInTheDocument();
    expect(screen.getByRole('button',{name:'Import downloaded file'})).toBeEnabled();
    expect(screen.getByText(/Browser download required/)).toBeInTheDocument();
  });
  it('keeps the readable preview when a successful refresh returns the same content', async () => {
    vi.mocked(ipc.fetchPublication).mockResolvedValue(publication.documentId!);
    render(<PublicationPreview publication={publication} offline={false} onBack={vi.fn()} onChanged={vi.fn()} onUse={vi.fn()} />);
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    fireEvent.click(screen.getByRole('button',{name:'Refresh copy'}));
    await waitFor(()=>expect(screen.getByRole('button',{name:'Use in a question'})).toBeEnabled());
    expect(screen.getByText('TEST FIXTURE: exact 1.2300')).toBeInTheDocument();
  });
  it('imports an official export offline into the exact selected publication', async () => {
    vi.mocked(dialog.open).mockResolvedValue('C:/public/report.docx');
    vi.mocked(ipc.importPublicationFile).mockResolvedValue('library:imported:exact');
    const use=vi.fn(), changed=vi.fn();
    render(<PublicationPreview publication={{...publication, documentId:null,local:false}} offline onBack={vi.fn()} onChanged={changed} onUse={use} />);
    fireEvent.click(screen.getByRole('button',{name:'Import downloaded file'}));
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    expect(ipc.importPublicationFile).toHaveBeenCalledWith(publication.id,'C:/public/report.docx');
    expect(ipc.fetchPublication).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button',{name:'Use in a question'}));
    expect(use).toHaveBeenCalledWith({kind:'document',documentId:'library:imported:exact',title:publication.title});
    expect(changed).toHaveBeenCalledOnce();
  });
  it('saves the original using its stored format rather than its catalogue extension', async () => {
    vi.mocked(ipc.getPublicationDocument).mockResolvedValue({...publication,format:'docx'});
    render(<PublicationPreview publication={publication} offline onBack={vi.fn()} onChanged={vi.fn()} />);
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    fireEvent.click(screen.getByRole('button',{name:'Save original file'}));
    await waitFor(()=>expect(dialog.save).toHaveBeenCalledWith({defaultPath:'Official-report.docx'}));
  });
  it('opens offline and hands off the exact document without downloading or submitting', async () => {
    const use = vi.fn(); render(<PublicationPreview publication={publication} offline onBack={vi.fn()} onChanged={vi.fn()} onUse={use} />);
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    expect(ipc.fetchPublication).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Use in a question' }));
    expect(use).toHaveBeenCalledWith({ kind: 'document', documentId: 'library:exact:abc', title: 'Official report' });
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    await waitFor(() => expect(ipc.getPublicationPreview).toHaveBeenLastCalledWith('library:exact:abc', 5));
  });
  it('prevents downloading in offline mode', () => {
    render(<PublicationPreview publication={{ ...publication, documentId: null, local: false }} offline onBack={vi.fn()} onChanged={vi.fn()} />);
    expect(screen.getByRole('button', { name: 'Download and preview' })).toBeDisabled();
  });
  it('does not offer readable-content handoff for image-only documents', async () => {
    vi.mocked(ipc.getPublicationPreview).mockResolvedValue({ documentId: 'library:exact:abc', offset: 0, total: 0, passages: [] });
    render(<PublicationPreview publication={{ ...publication, local: false, error: 'No extractable text' }} offline onBack={vi.fn()} onChanged={vi.fn()} onUse={vi.fn()} />);
    await screen.findByText(/No extractable text/);
    expect(screen.queryByRole('button', { name: 'Use in a question' })).not.toBeInTheDocument();
  });
  it('retains the readable preview after a failed refresh and reloads availability', async () => {
    vi.mocked(ipc.fetchPublication).mockRejectedValue(new Error('HTTP 403'));
    const changed = vi.fn();
    render(<PublicationPreview publication={publication} offline={false} onBack={vi.fn()} onChanged={changed} onUse={vi.fn()} />);
    await screen.findByText('TEST FIXTURE: exact 1.2300');
    fireEvent.click(screen.getByRole('button', { name: 'Refresh copy' }));
    await screen.findByRole('alert');
    expect(ipc.fetchPublication).toHaveBeenCalledWith(publication.id, true);
    expect(changed).toHaveBeenCalledOnce();
    expect(screen.getByText('TEST FIXTURE: exact 1.2300')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Use in a question' })).toBeEnabled();
  });
});
