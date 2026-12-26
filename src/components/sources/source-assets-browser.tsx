import { useEffect, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowLeft, ExternalLink, Search, X } from 'lucide-react';
import type { SourceAsset } from '@contracts/index';
import { getPublicationDocument, getSourceAssetsPage, type Publication, type SourceAssetPage, type SourceSelection } from '@/lib/ipc';
import { PublicationPreview } from './publication-preview';
import { errorMessage } from '@/components/data-library/explore/source-utils';

interface SourceAssetsBrowserProps {
  kind: 'documents' | 'registers';
  revision: number;
  onClose: () => void;
  externalSearch?: string;
  onUse?: (selection: SourceSelection) => void;
}
export function SourceAssetsBrowser({ kind, revision, onClose, externalSearch, onUse }: SourceAssetsBrowserProps) {
  const [query, setQuery] = useState('');
  const [search, setSearch] = useState('');
  const [page, setPage] = useState<SourceAssetPage | null>(null);
  const [publisher, setPublisher] = useState('');
  const [topic, setTopic] = useState('');
  const [offset, setOffset] = useState(0);
  const [selected, setSelected] = useState<SourceAsset | null>(null);
  const [publication, setPublication] = useState<Publication | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    let active = true;
    setLoading(true); setError(null); setSelected(null); setPublication(null);
    void getSourceAssetsPage(kind, externalSearch ?? search, publisher || null, topic || null, offset).then(value => { if (active) setPage(value); })
      .catch(value => { if (active) setError(errorMessage(value)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [kind, externalSearch, search, publisher, topic, offset, revision]);
  useEffect(() => {
    if (!selected || kind !== 'documents') return;
    let active = true;
    setPublication(null); setLoading(true);
    void getPublicationDocument(selected.id).then(value => { if (active) setPublication(value); })
      .catch(value => { if (active) setError(errorMessage(value)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [selected?.id, kind]);
  const items = page?.items ?? [];
  return <section className="source-assets-browser" aria-label={'Stored ' + kind}>
    <header><h3>Stored {kind}</h3><button className="icon-button" type="button" onClick={onClose} aria-label="Close stored content"><X /></button></header>
    {externalSearch === undefined && <form className="source-browser-search" onSubmit={event => { event.preventDefault(); setSearch(query.trim()); setOffset(0); }}><label><Search /><input aria-label={'Search stored ' + kind} value={query} onChange={event => setQuery(event.target.value)} placeholder={'Search ' + kind} /></label><button className="quiet-button" type="submit">Search</button></form>}
    <div className="source-browser-toolbar"><label className="source-browser-filter"><span>Publisher</span><select aria-label="Stored content publisher" value={publisher} onChange={event => { setPublisher(event.target.value); setOffset(0); }}><option value="">All publishers</option>{page?.publishers.map(p => <option key={p.id} value={p.id}>{p.label}</option>)}</select></label>{kind === 'registers' && <label className="source-browser-filter"><span>Topic</span><select aria-label="Register topic" value={topic} onChange={event => { setTopic(event.target.value); setOffset(0); }}><option value="">All topics</option>{page?.topics.map(t => <option key={t} value={t}>{t}</option>)}</select></label>}</div>
    {error && <p role="alert" className="sources-error">{error}</p>}
    {selected && kind === 'documents' ? publication ? <PublicationPreview key={selected.id} publication={publication} offline onBack={() => setSelected(null)} onChanged={() => {}} onUse={onUse} /> : <div><button type="button" className="quiet-button" onClick={() => setSelected(null)}>Back to list</button>{loading && <p role="status">Reading stored publication…</p>}</div> : selected ? <article className="source-asset-preview"><button className="quiet-button" type="button" onClick={() => setSelected(null)}><ArrowLeft /> Back to list</button><h3>{selected.title}</h3><p>{selected.issuer}</p>{selected.preview.map((text, index) => <p dir="auto" key={index}>{text}</p>)}{!selected.preview.length && <p>No searchable text is stored for this item.</p>}{selected.officialUrl?.startsWith('https://') && <button className="quiet-button" type="button" onClick={() => void openUrl(selected.officialUrl!)}><ExternalLink /> Official source</button>}</article> : <div className="source-asset-list">{loading ? <p role="status">Loading stored content…</p> : items.length ? items.map(item => <button type="button" key={item.id} onClick={() => setSelected(item)}><strong>{item.title}</strong><span>{item.issuer}</span></button>) : <p>No stored {kind} match this view.</p>}</div>}
    {!selected && page && page.total > 50 && <nav className="source-pagination" aria-label="Stored content pages"><span>{offset + 1}–{Math.min(offset + 50, page.total)} of {page.total}</span><button type="button" className="quiet-button" disabled={loading || offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous</button><button type="button" className="quiet-button" disabled={loading || offset + 50 >= page.total} onClick={() => setOffset(offset + 50)}>Next</button></nav>}
  </section>;
}
