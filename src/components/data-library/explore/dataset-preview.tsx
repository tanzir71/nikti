
import { useEffect, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowLeft, Download, ExternalLink, Import, MessageSquare, RefreshCw } from 'lucide-react';
import type { CatalogueDataset, DatasetAnswer, DatasetRowsPage } from '@contracts/index';
import { getDatasetRows } from '@/lib/ipc';
import { errorMessage, officialUrl } from './source-utils';

interface DatasetPreviewProps {
  dataset: CatalogueDataset;
  answer: DatasetAnswer | null;
  busy: boolean;
  offline: boolean;
  browserRequired?: boolean;
  onBack: () => void;
  onDownload?: () => void;
  onImport: () => void;
  onRefresh?: () => void;
  onUse?: () => void;
  onExport?: () => void;
}

export function DatasetPreview({ dataset, answer, busy, offline, browserRequired = false, onBack, onDownload, onImport, onRefresh, onUse, onExport }: DatasetPreviewProps) {
  const [tableId, setTableId] = useState(answer?.tables[0]?.tableId ?? '');
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<DatasetRowsPage | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const tables = answer?.tables;
  useEffect(() => {
    if (!tables?.some(table => table.tableId === tableId)) {
      setTableId(tables?.[0]?.tableId ?? ''); setOffset(0);
    }
  }, [tables, tableId]);
  useEffect(() => {
    let active = true;
    setPage(null); setError(null);
    if (!tableId) { setLoading(false); return; }
    setLoading(true);
    void getDatasetRows(dataset.datasetId, tableId, offset, 50).then(value => {
      if (active) setPage(value);
    }).catch(value => { if (active) setError(errorMessage(value)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [dataset.datasetId, tableId, offset, answer]);
  const table = tables?.find(item => item.tableId === tableId);
  const url = officialUrl(dataset);
  const usable = Boolean(tables?.some(item => item.nRows > 0));
  return <section className="source-dataset-preview" aria-label="Dataset preview">
    <button type="button" className="quiet-button" onClick={onBack}><ArrowLeft /> Back to data</button>
    <header>
      <div><h2>{dataset.titleEn ?? dataset.titleAr ?? dataset.nativeId}</h2><p>{answer?.publisherChain ?? dataset.publisherNameEn ?? dataset.publisherNameAr}</p></div>
      {usable && onUse && <button type="button" className="primary-button" onClick={onUse}><MessageSquare /> Use in a question</button>}
    </header>
    <div className="source-preview-meta">
      <span>{answer === null ? 'Reading stored data…' : usable ? 'On this device' : browserRequired ? 'Browser download required' : 'Not downloaded'}</span>
      {(table?.periodRange ?? dataset.timeCoverage) && <span>Data periods: {table?.periodRange ?? dataset.timeCoverage}</span>}
      {table && [...new Set(table.columns.flatMap(column => column.basePeriod ? [column.basePeriod] : []))].map(base => <span key={base}>Base period: {base}</span>)}
      {answer?.stale && <span className="source-update-note">An update may be due; this stored copy remains usable.</span>}
      {dataset.updatedAt && <span>Publisher updated: {dataset.updatedAt}</span>}
      {url && <button type="button" className="quiet-button" onClick={() => void openUrl(url)}><ExternalLink /> Official source</button>}
    </div>
    {dataset.descriptionEn && <p className="source-dataset-description">{dataset.descriptionEn}</p>}
    {!usable && browserRequired && <p className="source-access-message">Open the official source, download its data file, then choose Import downloaded file below.</p>}
    {tables && tables.length > 1 && <label className="source-sheet-selector">Sheet or series<select aria-label="Sheet or series" value={tableId} onChange={event => { setTableId(event.target.value); setOffset(0); }}>{tables.map(item => <option key={item.tableId} value={item.tableId}>{item.sheet ?? 'Table'}</option>)}</select></label>}
    {error && <p className="sources-error" role="alert">{error}</p>}
    {answer === null || loading ? <p role="status">Loading stored rows…</p> : table && page ? <>
      <div className="source-preview-table"><table><thead><tr>{table.columns.map(column => <th key={column.key}>{column.labelEn}{column.unit && column.unit !== 'unknown' ? ' (' + column.unit + ')' : ''}{column.scale ? ' × 10^' + column.scale : ''}</th>)}</tr></thead>
        <tbody>{page.rows.map((row, index) => <tr key={offset + index} title={page.origins[index] ? 'Source snapshot: ' + page.origins[index].snapshotSha256 + ' · ' + page.origins[index].locator : undefined}>{table.columns.map((column, cell) => <td key={column.key}>{row[cell] ?? ''}</td>)}</tr>)}</tbody></table></div>
      <nav className="source-pagination" aria-label="Table pages"><span>{page.total ? (offset + 1).toLocaleString() + '–' + Math.min(offset + page.rows.length, page.total).toLocaleString() : '0'} of {page.total.toLocaleString()} stored rows</span><button type="button" className="quiet-button" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 50))}>Previous rows</button><button type="button" className="quiet-button" disabled={offset + 50 >= page.total} onClick={() => setOffset(offset + 50)}>Next rows</button></nav>
    </> : <div className="sources-empty">No data has been downloaded for this dataset yet.</div>}
    {table && <p className="source-preview-note">Values are shown as stored. {table.unparsedRows > 0 ? table.unparsedRows.toLocaleString() + ' rows could not be read. ' : ''}{table.columns.some(column => column.kind === 'numeric' && column.unit === 'unknown') ? 'Some units were not stated by the publisher.' : ''}</p>}
    <footer>
      {!usable && onDownload && <button type="button" className="primary-button" disabled={busy || offline} onClick={onDownload}><Download /> Download and preview</button>}
      {onRefresh && <button type="button" className="quiet-button" disabled={busy || offline} onClick={onRefresh}><RefreshCw /> Check for update</button>}
      <button type="button" className="quiet-button" disabled={busy} onClick={onImport}><Import /> Import downloaded file</button>
      {usable && answer?.exportAllowed && onExport && <button type="button" className="quiet-button" disabled={busy} onClick={onExport}>Export data appendix</button>}
    </footer>
  </section>;
}
