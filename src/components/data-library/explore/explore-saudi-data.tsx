
import { useEffect, useMemo, useState } from 'react';
import { open, save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowLeft, Database, ExternalLink, Import, RefreshCw, Search } from 'lucide-react';
import type { CatalogueBrowseOptions, CatalogueCategorySummary, CatalogueDataset, CataloguePage, CatalogueSourceSummary, DatasetAnswer, DatasetFetchOutcome, HostReachability, SourceAsset, SourceContentType, SourceItemsPage, SourceRegisterEntry } from '@contracts/index';
import { exportDatasetAppendix, fetchDataset, getCataloguePage, getCatalogueSources, getDatasetAnswer, getHostReachability, getSourceRegister, importCatalogueFile, importDatasetFile, refreshPacks, syncCatalogues } from '@/lib/ipc';
import { CatalogueRow } from './catalogue-row';
import { DatasetPreview } from './dataset-preview';
import { HostStateBanner } from './host-state-banner';
import { browserDownloadRequired, datasetHostState, downloadable, errorMessage, publicationBrowserRequired, sourceLabel, topicLabel } from './source-utils';
import { getSourceItemsPage, type Publication, type SourceSelection } from '@/lib/ipc';
import { PublicationPreview } from '@/components/sources/publication-preview';

interface ExploreSaudiDataProps {
  initialSources?: CatalogueSourceSummary[];
  initialDatasets?: CatalogueDataset[];
  initialCategories?: CatalogueCategorySummary[];
  initialRegister?: SourceRegisterEntry[];
  initialReachability?: HostReachability[];
  loadOnMount?: boolean;
  offline?: boolean;
  settingsOpen?: boolean;
  revision?: number;
  onUseDataset?: (dataset: CatalogueDataset) => void;
  onUseSource?: (selection: SourceSelection) => void;
  onDataChanged?: () => void;
}
const emptyDatasets: CatalogueDataset[] = [];
const emptySources: CatalogueSourceSummary[] = [];
const emptyRegister: SourceRegisterEntry[] = [];
const emptyReachability: HostReachability[] = [];
const emptyPage: CataloguePage = { datasets: [], total: 0, localDatasetIds: [], publishers: [], categories: [] };
const pageSize = 50;
const levelLabels: Record<string, string> = { l1: 'Catalogue only', l2: 'Downloaded', l3: 'Prepared' };

export function ExploreSaudiData({ initialSources = emptySources, initialDatasets = emptyDatasets, initialRegister = emptyRegister, initialReachability = emptyReachability, loadOnMount = true, offline = false, settingsOpen = false, revision = 0, onUseDataset, onUseSource, onDataChanged }: ExploreSaudiDataProps) {
  const [tab, setTab] = useState<'local' | 'discover'>('local');
  const [contentType, setContentType] = useState<SourceContentType>('datasets');
  const [content, setContent] = useState<SourceItemsPage | null>(null);
  const [asset, setAsset] = useState<SourceAsset | null>(null);
  const [publication, setPublication] = useState<Publication | null>(null);
  const [query, setQuery] = useState('');
  const [search, setSearch] = useState('');
  const [publisher, setPublisher] = useState('');
  const [category, setCategory] = useState('');
  const [source, setSource] = useState('');
  const [frequency, setFrequency] = useState('');
  const [level, setLevel] = useState('');
  const [licence, setLicence] = useState('');
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<CataloguePage>(emptyPage);
  const [sources, setSources] = useState(initialSources);
  const [register, setRegister] = useState(initialRegister);
  const [reachability, setReachability] = useState(initialReachability);
  const [selected, setSelected] = useState<CatalogueDataset | null>(null);
  const [answer, setAnswer] = useState<DatasetAnswer | null>(null);
  const [outcome, setOutcome] = useState<DatasetFetchOutcome | null>(null);
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(loadOnMount);
  const [error, setError] = useState<string | null>(null);
  const [browseError, setBrowseError] = useState<string | null>(null);
  const [reload, setReload] = useState(0);
  const options = useMemo<CatalogueBrowseOptions>(() => ({
    query: search || null, sourceId: source || null, publisher: publisher || null, category: category || null,
    frequency: frequency || null, level: level || null, licence: licence || null,
    localOnly: tab === 'local', offset, limit: pageSize,
  }), [search, source, publisher, category, frequency, level, licence, tab, offset]);

  useEffect(() => {
    if (contentType !== 'datasets') return;
    let active = true;
    setLoading(true); setBrowseError(null);
    const operation = loadOnMount ? getCataloguePage(options) : Promise.resolve(staticPage(initialDatasets, options));
    void operation.then(next => { if (active) setPage(next); }).catch(value => {
      if (active) setBrowseError(errorMessage(value));
    }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [contentType, options, reload, revision, loadOnMount, initialDatasets]);

  useEffect(() => {
    if (contentType === 'datasets') return;
    let active = true; setLoading(true); setBrowseError(null);
    const operation = loadOnMount ? getSourceItemsPage({query: search || null, publisher: publisher || null, topic: category || null, contentType, localOnly: tab === 'local', offset, limit: pageSize}) : Promise.resolve({ items: [], total: 0, offset, publishers: [], topics: [], downloadableDatasetCount: 0 });
    void operation.then(next => {
      if (!active) return;
      setContent(next);
      setAsset(current => {
        if (!current) return null;
        const updated = next.items.find(item => item.kind === 'register' && item.asset.id === current.id);
        return updated?.kind === 'register' ? updated.asset : current;
      });
      setPublication(current => {
        if (!current) return null;
        const updated = next.items.find(item => item.kind === 'publication' && item.publication.id === current.id);
        return updated?.kind === 'publication' ? updated.publication : current;
      });
    }).catch(value => { if (active) setBrowseError(errorMessage(value)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [contentType, search, publisher, category, tab, offset, reload, revision, loadOnMount]);

  useEffect(() => {
    if (!loadOnMount) return;
    let active = true;
    void Promise.all([getSourceRegister(), getHostReachability(), getCatalogueSources()]).then(([entries, states, nextSources]) => {
      if (active) { setRegister(entries); setReachability(states); setSources(nextSources); }
    }).catch(value => { if (active) setError(errorMessage(value)); });
    return () => { active = false; };
  }, [loadOnMount, reload, revision]);

  useEffect(() => {
    if (!selected || !loadOnMount) return;
    let active = true;
    void getDatasetAnswer(selected.datasetId).then(next => {
      if (active) { setAnswer(next); setSelected(next.dataset); }
    }).catch(value => { if (active) setError(errorMessage(value)); });
    return () => { active = false; };
  }, [selected?.datasetId, revision, reload, loadOnMount]);

  function changed() { setReload(value => value + 1); onDataChanged?.(); }
  function resetBrowse() { setOffset(0); setSelected(null); setPublication(null); setAsset(null); setAnswer(null); setOutcome(null); }
  async function run(operation: () => Promise<void>) {
    setBusy(true); setError(null);
    try { await operation(); }
    catch (value) { setError(errorMessage(value)); }
    finally { setBusy(false); changed(); }
  }
  function select(dataset: CatalogueDataset) {
    setSelected(dataset); setAnswer(null); setOutcome(null); setError(null);
  }
  async function download(dataset: CatalogueDataset, resourceId: string | null = null) {
    setSelected(dataset); setOutcome(null);
    await run(async () => {
      const next = await fetchDataset(dataset.datasetId, resourceId);
      setOutcome(next);
      const stored = await getDatasetAnswer(dataset.datasetId);
      setAnswer(stored); setSelected(stored.dataset);
    });
  }
  async function importOne(dataset: CatalogueDataset) {
    const selectedPath = await open({ multiple: false, directory: false, filters: [{ name: 'Official dataset file', extensions: ['csv', 'tsv', 'json', 'xlsx', 'xls', 'xml', 'pdf'] }] });
    if (typeof selectedPath !== 'string') return;
    setSelected(dataset); setOutcome(null);
    await run(async () => {
      setOutcome(await importDatasetFile(dataset.datasetId, selectedPath));
      const stored = await getDatasetAnswer(dataset.datasetId); setAnswer(stored); setSelected(stored.dataset);
    });
  }
  async function refreshCatalogue(sourceId: string | null) {
    if (offline) return;
    await run(async () => {
      const results = await syncCatalogues(sourceId);
      const failures = results.filter(result => result.message && result.status !== 'ready');
      if (failures.length) setError(failures.map(result => sourceLabel(result.sourceId) + ': ' + result.message).join(' · '));
    });
  }
  async function importCatalogue(sourceId: string) {
    const path = await open({ multiple: false, directory: false, filters: [{ name: 'Official catalogue export', extensions: sourceId === 'gastat_pubs' ? ['html', 'htm'] : ['json'] }] });
    if (typeof path !== 'string') return;
    await run(async () => { await importCatalogueFile(sourceId, path); });
  }
  async function refreshSelected(dataset: CatalogueDataset) {
    if (dataset.sourceId === 'nsdp' || (dataset.sourceId === 'datasaudi' && answer?.tables.some(table => table.tableId.startsWith('prepared:')))) {
      await run(async () => { await refreshPacks(dataset.sourceId === 'nsdp' ? 'nsdp_sdmx' : 'datasaudi'); });
    } else await download(dataset);
  }
  async function exportAppendix(value: DatasetAnswer) {
    const path = await save({ defaultPath: value.dataset.nativeId.replace(/[^\p{L}\p{N}._-]+/gu, '-') + '-data-appendix.json', filters: [{ name: 'Data appendix', extensions: ['json'] }] });
    if (path) await run(async () => { await exportDatasetAppendix(value.dataset.datasetId, path); });
  }

  return <section className="explore-saudi-data source-browser">
    <form className="source-browser-search" onSubmit={event => { event.preventDefault(); setSearch(query.trim()); resetBrowse(); }}>
      <label><Search /><input aria-label="Search sources" value={query} onChange={event => setQuery(event.target.value)} placeholder="Search data, topics, or publishers… · ابحث عن البيانات" /></label>
      <button type="submit" className="primary-button">Search</button>
    </form>
    <div className="source-browser-toolbar">
      <div className="source-browser-tabs" role="tablist" aria-label="Data location">
        <button type="button" role="tab" aria-selected={tab === 'local'} onClick={() => { setTab('local'); setPublisher(''); setCategory(''); resetBrowse(); }}>On this device</button>
        <button type="button" role="tab" aria-selected={tab === 'discover'} onClick={() => { setTab('discover'); setPublisher(''); setCategory(''); resetBrowse(); }}>Find more</button>
      </div>
      <label className="source-browser-filter"><span>Content</span><select aria-label="Content type" value={contentType} onChange={event => { setContentType(event.target.value as SourceContentType); setPublisher(''); setCategory(''); resetBrowse(); }}><option value="all">All content</option><option value="datasets">Datasets</option><option value="publications">Publications</option><option value="registers">Registers</option></select></label>
      <label className="source-browser-filter"><span>Publisher</span><select aria-label="Publisher" value={publisher} onChange={event => { setPublisher(event.target.value); resetBrowse(); }}><option value="">All publishers</option>{(contentType !== 'datasets' ? content?.publishers ?? [] : page.publishers).map(item => <option key={item.id} value={item.id}>{item.label}</option>)}</select></label>
      <label className="source-browser-filter"><span>Topic</span><select aria-label="Topic" value={category} onChange={event => { setCategory(event.target.value); resetBrowse(); }}><option value="">All topics</option>{(contentType !== 'datasets' ? content?.topics ?? [] : page.categories.filter(item => item.count > 0).map(item => item.label)).map(label => <option key={label} value={label}>{topicLabel(label)}</option>)}</select></label>
      {tab === 'discover' && <button type="button" className="quiet-button" disabled={busy || offline} onClick={() => void refreshCatalogue(null)}><RefreshCw className={busy ? 'spin' : ''} /> Check catalogues</button>}
    </div>
    {settingsOpen && contentType === 'datasets' && <section className="source-browser-advanced" aria-label="Advanced source settings">
      <div className="source-technical-filters">
        <Filter label="Catalogue" value={source} options={sources.map(item => item.id)} onChange={value => { setSource(value); resetBrowse(); }} labels={sourceLabel} />
        <Filter label="Frequency" value={frequency} options={['daily', 'weekly', 'monthly', 'quarterly', 'yearly', 'unknown']} onChange={value => { setFrequency(value); resetBrowse(); }} />
        <Filter label="Storage level" value={level} options={['l1', 'l2', 'l3']} labels={value => levelLabels[value] ?? value} onChange={value => { setLevel(value); resetBrowse(); }} />
        <Filter label="Licence" value={licence} options={['open', 'attribution', 'non_commercial', 'no_derivatives', 'restricted', 'unknown']} onChange={value => { setLicence(value); resetBrowse(); }} />
      </div>
      {(source || frequency || level || licence) && <button type="button" className="quiet-button" onClick={() => { setSource(''); setFrequency(''); setLevel(''); setLicence(''); resetBrowse(); }}>Clear advanced filters</button>}
      <details><summary>Catalogue connections</summary><div className="source-catalogue-connections">{sources.map(item => <article key={item.id}><div><strong>{sourceLabel(item.id)}</strong><small>{item.lastAttemptAt ? 'Last checked: ' + item.lastAttemptAt : 'Not checked'} · {item.records.toLocaleString()} catalogue entries</small>{item.message && <p>{item.message}</p>}</div>{['datasaudi', 'cma_odl'].includes(item.id) && <button type="button" className="quiet-button" disabled={busy || offline} onClick={() => void refreshCatalogue(item.id)}>Check source</button>}{['odp', 'kapsarc', 'gastat_pubs'].includes(item.id) && <button type="button" className="quiet-button" disabled={busy} onClick={() => void importCatalogue(item.id)}><Import /> Import catalogue</button>}</article>)}</div></details>
      <details className="source-register-view"><summary>Connection details</summary><div className="source-register-grid">{reachability.map(item => <HostStateBanner key={item.host} host={item.host} state={item.state} evidence={item.evidence} checkedAt={item.lastCheckedAt} />)}{!reachability.length && <p>No connections have been checked on this device.</p>}</div></details>
    </section>}
    {!settingsOpen && (source || frequency || level || licence) && <button type="button" className="quiet-button" onClick={() => { setSource(''); setFrequency(''); setLevel(''); setLicence(''); resetBrowse(); }}>Advanced filters active · Clear</button>}
    {error && <p className="sources-error" role="alert">{error}</p>}
    {browseError && <p className="sources-error" role="alert">{browseError}</p>}
    {outcome?.state === 'blocked' && selected && <div className="source-access-message" role="status"><strong>{outcome.reason === 'paid' ? 'Subscription required' : 'Download needs attention'}</strong><p>{outcome.importHint.message}</p><div>{outcome.importHint.officialUrl && <button type="button" className="quiet-button" onClick={() => void openUrl(outcome.importHint.officialUrl!)}>Open official page</button>}{!['paid', 'licence_restricted'].includes(outcome.reason) && <button type="button" className="quiet-button" disabled={busy} onClick={() => void importOne(selected)}>Import file</button>}</div></div>}
    {outcome?.state === 'needsChoice' && selected && <div className="source-access-message"><strong>Choose a file</strong><div>{outcome.resources.map(resource => <button type="button" className="quiet-button" key={resource.id} disabled={busy || offline} onClick={() => void download(selected, resource.id)}>{resource.name} · {resource.format}</button>)}</div></div>}
    {outcome?.state === 'notTabular' && <p className="source-access-message">{outcome.libraryDocumentId ? 'Document saved. Browse it in Documents and registers below.' : 'This entry links to a publication page. Open the official source to browse its files.'}</p>}
    {selected ? <DatasetPreview key={selected.datasetId} dataset={selected} answer={answer} busy={busy} offline={offline} onBack={() => { setSelected(null); setAnswer(null); setOutcome(null); }}
      onDownload={!browserDownloadRequired(selected, datasetHostState(selected, register, reachability)) && downloadable(selected) ? () => void download(selected) : undefined}
      onImport={() => void importOne(selected)} onRefresh={answer?.tables.length ? () => void refreshSelected(selected) : undefined}
      browserRequired={browserDownloadRequired(selected, datasetHostState(selected, register, reachability))}
      onUse={onUseSource ? () => onUseSource({ kind: 'dataset', dataset: selected }) : onUseDataset ? () => onUseDataset(selected) : undefined}
      onExport={answer ? () => void exportAppendix(answer) : undefined} /> : contentType === 'datasets' ? <>
      <div className="source-results-caption"><span>{loading ? 'Loading data…' : page.total.toLocaleString() + (tab === 'local' ? ' datasets on this device' : ' catalogue entries')}{offline ? ' · Offline' : ''}</span>{search && <button type="button" className="quiet-button" onClick={() => { setQuery(''); setSearch(''); resetBrowse(); }}>Clear search</button>}</div>
      {loading ? <p className="sources-empty" role="status">Loading data…</p> : <div className="catalogue-dataset-list">{page.datasets.map(dataset => <CatalogueRow key={dataset.datasetId} dataset={dataset} localAvailable={page.localDatasetIds.includes(dataset.datasetId)} hostState={datasetHostState(dataset, register, reachability)} busy={busy} offline={offline}
        onSelect={() => void select(dataset)} onFetch={() => void download(dataset)} onImport={() => void select(dataset)} />)}
        {!page.datasets.length && <div className="sources-empty"><Database /><div><strong>{tab === 'local' && !search && !publisher && !category ? 'No data has been downloaded yet.' : 'No data matches these filters.'}</strong><p>{tab === 'local' ? 'Use Find more to download official data or import a file.' : 'Try a different search or check the catalogues.'}</p>{tab === 'local' && <button type="button" className="quiet-button" onClick={() => { setTab('discover'); resetBrowse(); }}>Find more data</button>}</div></div>}
      </div>}
      {page.total > pageSize && <nav className="source-pagination" aria-label="Dataset pages"><span>{(offset + 1).toLocaleString()}–{Math.min(offset + pageSize, page.total).toLocaleString()} of {page.total.toLocaleString()}</span><button type="button" className="quiet-button" disabled={offset === 0 || loading} onClick={() => setOffset(Math.max(0, offset - pageSize))}>Previous</button><button type="button" className="quiet-button" disabled={offset + pageSize >= page.total || loading} onClick={() => setOffset(offset + pageSize)}>Next</button></nav>}
    </> : null}
    {contentType !== 'datasets' && !selected && (publication ? <PublicationPreview key={publication.id} publication={publication} offline={offline} onBack={() => setPublication(null)} onChanged={changed} onUse={onUseSource} /> : asset ? <article className="source-asset-preview">
      <button className="quiet-button" type="button" onClick={() => setAsset(null)}><ArrowLeft /> Back to list</button>
      <h3 dir="auto">{asset.title}</h3><p>{asset.issuer}</p>
      {asset.updatedAt && <p>Stored listing date: {/^\d+$/.test(asset.updatedAt) ? new Date(Number(asset.updatedAt) * 1000).toLocaleString() : asset.updatedAt}</p>}
      {asset.preview.map((text, index) => <p dir="auto" key={index}>{text}</p>)}
      <p>The register shows the stored listing, not registration at an earlier date.</p>
      {asset.officialUrl?.startsWith('https://') && <button className="quiet-button" type="button" onClick={() => void openUrl(asset.officialUrl!)}><ExternalLink /> Official source</button>}
    </article> : <>
      <div className="source-results-caption"><span>{loading ? 'Loading content…' : (content?.total ?? 0).toLocaleString() + (tab === 'local' ? ' items on this device' : ' official source items')}{offline ? ' · Offline' : ''}</span></div>
      {loading ? <p className="sources-empty" role="status">Loading content…</p> : <div className="catalogue-dataset-list">{content?.items.map(item => item.kind === 'dataset' ? <CatalogueRow key={'dataset:' + item.dataset.datasetId} dataset={item.dataset} localAvailable={item.local} hostState={datasetHostState(item.dataset, register, reachability)} busy={busy} offline={offline} onSelect={() => select(item.dataset)} onFetch={() => void download(item.dataset)} onImport={() => select(item.dataset)} /> : item.kind === 'publication' ? <article className="source-browser-row" key={'publication:' + item.publication.id}>
        <button type="button" className="catalogue-row-title" onClick={() => setPublication(item.publication)}><strong dir="auto">{item.publication.title}</strong><small>{item.publication.publisher} · {item.publication.kind === 'register' ? 'Register' : item.publication.format.toUpperCase()} · {item.publication.versionDate ?? 'Date not stated'}</small></button>
        <span className="source-availability">{item.publication.local ? 'On this device' : publicationBrowserRequired(item.publication) ? 'Browser download required' : 'Not downloaded'}{item.publication.error && !publicationBrowserRequired(item.publication) ? ' · Last check failed' : ''}</span>
        <button type="button" className="quiet-button" onClick={() => setPublication(item.publication)}>{item.publication.local ? 'Preview' : 'View details'}</button>
      </article> : <article className="source-browser-row" key={'register:' + item.asset.id}>
        <button type="button" className="catalogue-row-title" onClick={() => setAsset(item.asset)}><strong dir="auto">{item.asset.title}</strong><small>{item.publisher} · Register entry</small></button><span className="source-availability">On this device</span><button type="button" className="quiet-button" onClick={() => setAsset(item.asset)}>Preview</button>
      </article>)}{!content?.items.length && <p className="sources-empty">{tab === 'local' ? 'No readable content matches. Use Find more or import an official file.' : 'No content matches. Discovery progress and unresolved publishers are in Source settings.'}</p>}</div>}
      {!!content && content.total > pageSize && <nav className="source-pagination" aria-label="Source result pages"><span>{offset + 1}–{Math.min(offset + pageSize, content.total)} of {content.total}</span><button type="button" className="quiet-button" disabled={offset === 0 || loading} onClick={() => setOffset(Math.max(0, offset - pageSize))}>Previous</button><button type="button" className="quiet-button" disabled={offset + pageSize >= content.total || loading} onClick={() => setOffset(offset + pageSize)}>Next</button></nav>}
    </>)}
  </section>;
}

function Filter({ label, value, options, onChange, labels = topicLabel }: { label: string; value: string; options: string[]; onChange: (value: string) => void; labels?: (value: string) => string }) {
  return <label className="source-browser-filter"><span>{label}</span><select aria-label={label} value={value} onChange={event => onChange(event.target.value)}><option value="">All</option>{options.map(option => <option key={option} value={option}>{labels(option)}</option>)}</select></label>;
}
function staticPage(datasets: CatalogueDataset[], options: CatalogueBrowseOptions): CataloguePage {
  const eligible = datasets.filter(dataset => !options.localOnly || ['l2', 'l3'].includes(dataset.level));
  const publishers = [...new Map(eligible.map(dataset => [dataset.publisherId ?? dataset.sourceId, dataset.publisherNameEn ?? dataset.sourceId])).entries()].map(([id, label]) => ({ id, label }));
  const topics = [...new Set(eligible.flatMap(dataset => dataset.categories.map(value => value.trim().replace(/\s+/g, ' ').toLowerCase())))];
  const shown = eligible.filter(dataset => (!options.sourceId || dataset.sourceId === options.sourceId) && (!options.publisher || dataset.publisherId === options.publisher) && (!options.category || dataset.categories.some(value => value.toLowerCase() === options.category)) && (!options.query || (dataset.titleEn ?? dataset.nativeId).toLowerCase().includes(options.query.toLowerCase())));
  return { datasets: shown.slice(options.offset, options.offset + pageSize), total: shown.length, localDatasetIds: shown.filter(dataset => ['l2', 'l3'].includes(dataset.level)).map(dataset => dataset.datasetId), publishers, categories: topics.map(label => ({ label, count: 1, mapped: 0, downloaded: 0, available: 0, importOnly: 0 })) };
}
