import { useEffect, useRef, useState } from 'react';
import { open, save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowLeft, ExternalLink } from 'lucide-react';
import { exportPublication, fetchPublication, getPublicationDocument, getPublicationPreview, importPublicationFile, type Publication, type PublicationPreview as Preview, type SourceSelection } from '@/lib/ipc';
import { errorMessage, publicationBrowserRequired } from '@/components/data-library/explore/source-utils';

interface PublicationPreviewProps { publication: Publication; offline: boolean; onBack: () => void; onChanged: () => void; onUse?: (selection: SourceSelection) => void }
export function PublicationPreview({ publication, offline, onBack, onChanged, onUse }: PublicationPreviewProps) {
  const [documentId, setDocumentId] = useState(publication.documentId);
  const [offset, setOffset] = useState(0);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const previousExternalDocument = useRef(publication.documentId);
  const managed = publication.id.startsWith('gov:') || publication.id.startsWith('register:');
  const browserRequired = publicationBrowserRequired(publication);
  useEffect(() => {
    if (previousExternalDocument.current === publication.documentId) return;
    previousExternalDocument.current = publication.documentId;
    // A list refresh can confirm the same version just opened by download();
    // do not erase its already-loaded preview in that case.
    if (documentId === publication.documentId) return;
    setDocumentId(publication.documentId); setPreview(null); setOffset(0);
  }, [publication.documentId, documentId]);
  useEffect(() => {
    if (!documentId) return;
    let active = true;
    setBusy(true); setError(null);
    void getPublicationPreview(documentId, offset).then(value => { if (active) setPreview(value); })
      .catch(value => { if (active) setError(errorMessage(value)); }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [documentId, offset]);
  async function download() {
    setBusy(true); setError(null);
    try { const id = await fetchPublication(publication.id, !!documentId); if (id !== documentId) setPreview(null); setDocumentId(id); setOffset(0); }
    catch (value) { setError(errorMessage(value)); }
    finally { setBusy(false); onChanged(); }
  }
  async function original() {
    if (!documentId) return;
    try {
      const metadata = await getPublicationDocument(documentId);
      const path = await save({ defaultPath: publication.title.replace(/[^\p{L}\p{N}._-]+/gu, '-') + '.' + metadata.format });
      if (path) await exportPublication(documentId, path);
    } catch (value) { setError(errorMessage(value)); }
  }
  async function importCopy() {
    setBusy(true); setError(null);
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Searchable publication', extensions: ['pdf', 'docx', 'html', 'htm'] }] });
      if (!path || Array.isArray(path)) return;
      const id = await importPublicationFile(publication.id, path); if (id !== documentId) setPreview(null); setDocumentId(id); setOffset(0);
    }
    catch (value) { setError(errorMessage(value)); }
    finally { setBusy(false); onChanged(); }
  }
  return <article className="source-asset-preview publication-preview">
    <button type="button" className="quiet-button" onClick={onBack}><ArrowLeft /> Back to results</button>
    <h3 dir="auto">{publication.title}</h3>
    <p>{publication.publisher} · {publication.language} · {publication.versionDate ?? 'Publication date not stated'}{publication.period ? ' · ' + publication.period : ''}</p>
    <div className="source-preview-actions">
      {publication.url.startsWith('https://') && <button type="button" className="quiet-button" onClick={() => void openUrl(publication.url)}><ExternalLink /> Official source</button>}
      {publication.publisherUrl?.startsWith('https://') && publication.publisherUrl !== publication.url && <button type="button" className="quiet-button" onClick={() => void openUrl(publication.publisherUrl!)}><ExternalLink /> Publisher page</button>}
      {managed && <button type="button" className="quiet-button" disabled={busy} onClick={() => void importCopy()}>Import downloaded file</button>}
      {documentId && <button type="button" className="quiet-button" onClick={() => void original()}>Save original file</button>}
      {documentId && managed && !browserRequired && <button type="button" className="quiet-button" disabled={busy || offline} onClick={() => void download()}>Refresh copy</button>}
      {documentId && !!preview?.total && onUse && <button type="button" className="primary-button" disabled={busy} onClick={() => onUse({ kind: 'document', documentId, title: publication.title })}>Use in a question</button>}
      {!documentId && !browserRequired && managed && <button type="button" className="primary-button" disabled={busy || offline} onClick={() => void download()}>Download and preview</button>}
    </div>
    {error && <p role="alert" className="sources-error">{error} · You can open the official source and import a searchable copy here.</p>}
    {publication.error && !error && <p className="sources-error">{browserRequired ? 'Access note: ' : 'Last check: '}{publication.error}{publication.local ? ' · The stored copy remains readable.' : ''}</p>}
    {busy && <p role="status">Reading publication…</p>}
    {preview?.passages.map((passage, index) => <section key={offset + index}><small>{passage.anchor ?? 'Page / section ' + passage.page} · SHA256 {passage.snapshotSha256}</small><p dir="auto">{passage.text}</p></section>)}
    {preview && preview.total > 5 && <nav className="source-pagination" aria-label="Publication pages"><span>{offset + 1}–{Math.min(offset + 5, preview.total)} of {preview.total} sections</span><button type="button" className="quiet-button" disabled={busy || offset === 0} onClick={() => setOffset(Math.max(0, offset - 5))}>Previous</button><button type="button" className="quiet-button" disabled={busy || offset + 5 >= preview.total} onClick={() => setOffset(offset + 5)}>Next</button></nav>}
    {!documentId && <p>{offline ? 'Not downloaded · Offline mode prevents new downloads; local files can still be imported.' : browserRequired ? 'Browser download required · Import a searchable PDF, DOCX or HTML copy.' : 'Not downloaded. Downloads are requested only when you choose them.'}</p>}
  </article>;
}
