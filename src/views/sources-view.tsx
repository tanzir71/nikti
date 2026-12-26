import { ArrowLeft, RefreshCw, Settings2, ShieldCheck, WifiOff } from 'lucide-react';
import { useEffect, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { readFile } from '@tauri-apps/plugin-fs';
import type { CatalogueDataset, PackStatus, PublicEgressEntry, SourceOverview } from '@contracts/index';
import {
  getPackStatus,
  getPublicOffline,
  listPublicEgress,
  listPublicSources,
  importPackFile,
  importLibraryPdf,
  importRegisterHtml,
  refreshPacks,
  setPublicOffline,
  setPublicSourceEnabled,
  listenPackUpdates,
  browseSourceAssets,
} from '@/lib/ipc';
import { extractPdfText } from '@/lib/pdf';
import { DataLibraryRow } from '@/components/sources/data-library-row';
import { ExploreSaudiData } from '@/components/data-library/explore';
import { SourceAssetsBrowser } from '@/components/sources/source-assets-browser';
import { GovernmentCoverage } from '@/components/sources/government-coverage';
import type { SourceSelection } from '@/lib/ipc';

interface SourcesViewProps { onClose: () => void; onUseDataset?: (dataset: CatalogueDataset) => void; onUseSource?: (selection: SourceSelection) => void }
export function SourcesView({ onClose, onUseDataset, onUseSource }: SourcesViewProps) {
  const [sources, setSources] = useState<SourceOverview[]>([]);
  const [packs, setPacks] = useState<PackStatus[]>([]);
  const [egress, setEgress] = useState<PublicEgressEntry[]>([]);
  const [offline, setOffline] = useState(false);
  const [loading, setLoading] = useState(true);
  const [refreshingPack, setRefreshingPack] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [revision, setRevision] = useState(0);
  const [assetKind, setAssetKind] = useState<'documents' | 'registers' | null>(null);
  const [storedAssets, setStoredAssets] = useState({ documents: false, registers: false });

  async function load() {
    setLoading(true);
    setError(null);
    try {
      const [nextSources, nextPacks, nextEgress, nextOffline, documents, registers] = await Promise.all([
        listPublicSources(), getPackStatus(), listPublicEgress(), getPublicOffline(),
        browseSourceAssets('documents'), browseSourceAssets('registers'),
      ]);
      setSources(nextSources);
      setPacks(nextPacks);
      setEgress(nextEgress);
      setOffline(nextOffline);
      setStoredAssets({ documents: documents.length > 0, registers: registers.length > 0 });
      setRevision(value => value + 1);
    } catch (value) {
      setError(value instanceof Error ? value.message : String(value));
    } finally {
      setLoading(false);
    }
  }

  async function refreshSaudi(sourceId: string | null) {
    setRefreshingPack(sourceId ?? 'all');
    setError(null);
    try {
      await refreshPacks(sourceId);
      setPacks(await getPackStatus());
      setEgress(await listPublicEgress());
    } catch (value) {
      setError(value instanceof Error ? value.message : String(value));
    } finally {
      setRefreshingPack(null);
    }
  }

  async function importSaudi(pack: PackStatus) {
    const importKind = pack.id === 'nsdp_sdmx'
      ? { name: 'NSDP SDMX', extensions: ['xml'] }
      : pack.id === 'cma_open_data'
        ? { name: 'CMA workbook', extensions: ['xlsx'] }
        : { name: 'DataSaudi response', extensions: ['json'] };
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [importKind],
    });
    if (typeof selected !== 'string') return;
    setRefreshingPack(pack.id);
    setError(null);
    try {
      await importPackFile(pack.id, selected);
      setPacks(await getPackStatus());
    } catch (value) {
      setError(value instanceof Error ? value.message : String(value));
    } finally {
      setRefreshingPack(null);
    }
  }

  async function importGovernmentDocument() {
    const selected = await open({ multiple: false, directory: false, filters: [{ name: 'Government PDF', extensions: ['pdf'] }] });
    if (typeof selected !== 'string') return;
    setRefreshingPack('saudi_documents'); setError(null);
    try {
      const bytes = await readFile(selected);
      const extracted = await extractPdfText(bytes);
      const fileName = selected.replace(/\\/g, '/').split('/').pop() ?? 'government-document.pdf';
      await importLibraryPdf(fileName, Array.from(bytes), extracted.pageCount, extracted.chunks);
      setPacks(await getPackStatus());
    } catch (value) { setError(value instanceof Error ? value.message : String(value)); }
    finally { setRefreshingPack(null); }
  }

  async function importCmaRegister() {
    const selected = await open({ multiple: false, directory: false, filters: [{ name: 'Saved register page', extensions: ['html', 'htm'] }] });
    if (typeof selected !== 'string') return;
    setRefreshingPack('saudi_registers'); setError(null);
    try { await importRegisterHtml('cma_registered_accounting_firms', selected); setPacks(await getPackStatus()); }
    catch (value) { setError(value instanceof Error ? value.message : String(value)); }
    finally { setRefreshingPack(null); }
  }

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const changed = () => { if (active) void load(); };
    changed();
    window.addEventListener('workbench-data-changed', changed);
    void listenPackUpdates(changed).then(stop => { if (active) unlisten = stop; else stop(); }).catch(() => {});
    return () => { active = false; unlisten?.(); window.removeEventListener('workbench-data-changed', changed); };
  }, []);

  return <section className="sources-view">
    <header>
      <button className="icon-button" type="button" onClick={onClose} aria-label="Back to threads"><ArrowLeft /></button>
      <div><h1>Sources</h1><p>Browse your stored data or find more official data.</p></div>
      <button className="quiet-button" type="button" aria-expanded={settingsOpen} onClick={() => setSettingsOpen(value => !value)}><Settings2 /> Source settings</button>
    </header>
    {error && <p className="sources-error" role="alert">{error}</p>}
    {settingsOpen && <section className="source-settings-panels" aria-label="Source connection settings">
      <GovernmentCoverage offline={offline} revision={revision} />
      <div className="sources-settings-top">
        <label className="offline-switch"><WifiOff /><span><strong>Offline mode</strong><small>Browse stored data without external requests</small></span><input type="checkbox" checked={offline} onChange={event => {
          const next = event.target.checked; setOffline(next);
          void setPublicOffline(next).catch(value => { setOffline(!next); setError(value instanceof Error ? value.message : String(value)); });
        }} /></label>
        <button className="quiet-button" type="button" disabled={loading} onClick={() => void load()}><RefreshCw /> Reload local status</button>
      </div>
      <section className="sources-panel saudi-data-library">
        <header><div><h2>Prepared data updates</h2><p>Refresh status is separate from the stored data you can browse above.</p></div><button className="quiet-button" type="button" disabled={offline || refreshingPack !== null} onClick={() => void refreshSaudi(null)}><RefreshCw className={refreshingPack ? 'spin' : ''} /> Check for updates</button></header>
        <div className="data-library-list">
          {packs.map(pack => <DataLibraryRow key={pack.id} pack={pack} busy={refreshingPack !== null} refreshDisabled={offline}
            onRefresh={['nsdp_sdmx', 'datasaudi', 'saudi_documents', 'saudi_registers'].includes(pack.id) ? () => void refreshSaudi(pack.id) : undefined}
            onImport={pack.id === 'cma_open_data' || pack.id === 'nsdp_sdmx' || pack.id === 'datasaudi' ? () => void importSaudi(pack) : pack.id === 'saudi_documents' ? () => void importGovernmentDocument() : pack.id === 'saudi_registers' ? () => void importCmaRegister() : undefined} />)}
        </div>
      </section>
      <details className="sources-panel source-connector-settings"><summary>Connector switches</summary><div className="source-table" role="table" aria-label="Public data connectors">{sources.map(source => <article role="row" key={source.id}><span className={'source-state ' + source.status}><i />{source.status}</span><div><strong>{source.title}</strong><p>{source.capability}</p><small>{source.attribution} · {source.licence}</small></div><dl><div><dt>Last fetch</dt><dd>{source.lastFetch ? new Date(source.lastFetch * 1000).toLocaleString() : 'Never'}</dd></div><div><dt>Cache</dt><dd>{formatBytes(source.cacheBytes)}</dd></div><div><dt>Access</dt><dd>{source.auth}</dd></div><div><dt>Privacy</dt><dd>{source.privacy}</dd></div></dl><label className="source-toggle"><input type="checkbox" checked={source.enabled} onChange={event => {
        const enabled = event.target.checked; setSources(current => current.map(item => item.id === source.id ? { ...item, enabled } : item));
        void setPublicSourceEnabled(source.id, enabled).catch(value => { setSources(current => current.map(item => item.id === source.id ? { ...item, enabled: !enabled } : item)); setError(value instanceof Error ? value.message : String(value)); });
      }} /><span>{source.enabled ? 'Enabled' : 'Disabled'}</span></label></article>)}</div></details>
      <details className="sources-panel source-request-settings"><summary><ShieldCheck /> Request log <span>{egress.length.toLocaleString()} requests</span></summary>{egress.length === 0 ? <div className="sources-empty">No logged requests have left this device.</div> : <div className="egress-table"><table><thead><tr><th>Time</th><th>Source</th><th>Request URL</th><th>Status</th><th>Bytes</th><th>Cache</th><th>Outcome</th></tr></thead><tbody>{egress.map(entry => <tr key={entry.id}><td>{new Date(entry.requestedAt * 1000).toLocaleString()}</td><td>{entry.source}</td><td><code title={entry.url}>{entry.url}</code></td><td>{entry.status ?? '—'}</td><td>{formatBytes(entry.bytes)}</td><td>{entry.cacheHit ? 'hit' : 'miss'}</td><td>{entry.error ?? entry.outcome}</td></tr>)}</tbody></table></div>}</details>
    </section>}
    <ExploreSaudiData offline={offline} settingsOpen={settingsOpen} revision={revision} onUseDataset={onUseDataset} onUseSource={onUseSource} />
    <section className="sources-panel source-secondary-content">
      <header><h2>Documents and registers</h2><div>
        {storedAssets.documents && <button className="quiet-button" type="button" onClick={() => setAssetKind('documents')}>Browse documents</button>}
        {storedAssets.registers && <button className="quiet-button" type="button" onClick={() => setAssetKind('registers')}>Browse registers</button>}
        {!storedAssets.documents && !storedAssets.registers && <small>No stored content · Import in Source settings</small>}
      </div></header>
      {assetKind && <SourceAssetsBrowser key={assetKind} kind={assetKind} revision={revision} onClose={() => setAssetKind(null)} onUse={onUseSource} />}
    </section>
  </section>;
}

function formatBytes(bytes: number) { if (bytes < 1024) return `${bytes} B`; if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`; return `${(bytes / (1024 * 1024)).toFixed(1)} MB`; }
