import type { DatasetAnswer, DatasetColumnProfile, DatasetTableSummary } from '@contracts/index';
import { AlertTriangle, BarChart3, FileDown, Layers3, Pin, Table2 } from 'lucide-react';

interface DatasetAnswerCardProps {
  answer: DatasetAnswer;
  onShowAll?: (tableId: string) => void;
  onMeasure?: (measure: string) => void;
  onDimension?: (dimension: string) => void;
  onAddToReport?: () => void;
  onPinRefresh?: () => void;
  onOpenDataset?: (datasetId: string) => void;
  onSuggestMapping?: () => void;
}

export function DatasetAnswerCard({ answer, onShowAll, onMeasure, onDimension, onAddToReport, onPinRefresh, onOpenDataset, onSuggestMapping }: DatasetAnswerCardProps) {
  const title = answer.dataset.titleEn ?? answer.dataset.titleAr ?? answer.dataset.nativeId;
  const table = answer.tables[0];
  const measures = table?.columns.filter(column => column.kind === 'numeric').slice(0, 5) ?? [];
  const dimensions = table?.columns.filter(column => column.kind === 'dimension').slice(0, 5) ?? [];
  const unparsed = answer.tables.reduce((total, item) => total + item.unparsedRows, 0);
  const unitUnknown = measures.some(measure => measure.unit === 'unknown');
  return <article className="dataset-answer-card" dir="auto">
    <header>
      <div><span className="eyebrow">Official dataset</span><h3>{title}</h3><p>{answer.publisherChain}</p></div>
      <div className="dataset-answer-badges">
        <span className={`coverage-level ${answer.dataset.level}`}>{levelLabel(answer.dataset.level)}</span>
        <span>{answer.dataset.licence ?? 'Licence not stated'}</span>
        {answer.stale && <span className="warning">Update may be overdue</span>}
        {answer.imported && <span>Imported</span>}
      </div>
    </header>
    <dl className="dataset-answer-meta">
      <div><dt>Period</dt><dd>{table?.periodRange ?? answer.dataset.timeCoverage ?? 'Not stated'}</dd></div>
      <div><dt>Updated</dt><dd>{answer.dataset.updatedAt ?? 'Not stated'}</dd></div>
      <div><dt>Rows</dt><dd>{answer.tables.reduce((total, item) => total + item.nRows, 0).toLocaleString()}</dd></div>
      <div><dt>Tables</dt><dd>{answer.tables.length}</dd></div>
    </dl>
    {table ? <AutomaticView table={table} /> : <div className="dataset-empty"><Table2 /><p>This dataset is available but has not been downloaded yet.</p></div>}
    {(unparsed > 0 || unitUnknown) && <div className="dataset-profile-note"><AlertTriangle /><span>{[unparsed > 0 ? `${unparsed} rows could not be read` : '', unitUnknown ? 'unit not stated' : ''].filter(Boolean).join(' · ')}</span></div>}
    {answer.alsoPublishedBy.length > 0 && <div className="dataset-lineage"><Layers3 /><span>Also published by {answer.alsoPublishedBy.map((dataset, index) => <span key={dataset.datasetId}>{index > 0 && ', '}<button type="button" onClick={() => onOpenDataset?.(dataset.datasetId)}>{dataset.publisherNameEn ?? dataset.sourceId}</button></span>)}</span></div>}
    <div className="dataset-follow-ups">
      {measures.map(measure => <button type="button" className="quiet-button" key={measure.key} onClick={() => onMeasure?.(measure.key)}><BarChart3 /> Chart {measure.labelEn}</button>)}
      {dimensions.map(dimension => <button type="button" className="quiet-button" key={dimension.key} onClick={() => onDimension?.(dimension.key)}>Filter by {dimension.labelEn}</button>)}
      {table && <button type="button" className="quiet-button" onClick={() => onShowAll?.(table.tableId)}>Show all rows</button>}
      <button type="button" className="quiet-button" onClick={onPinRefresh}><Pin /> Pin and refresh</button>
      <button type="button" className="quiet-button" onClick={onSuggestMapping}>Suggest mapping</button>
    </div>
    <footer>
      <div><strong>{answer.publisherChain}</strong><small>{answer.dataset.frequency} · {answer.dataset.access.replace('_', ' ')}</small></div>
      <button type="button" className="primary-button" disabled={!answer.exportAllowed} title={answer.exportAllowed ? 'Add this dataset to a data appendix' : 'This licence does not allow report export'} onClick={onAddToReport}><FileDown /> Add to data appendix</button>
    </footer>
  </article>;
}

function AutomaticView({ table }: { table: DatasetTableSummary }) {
  const period = table.columns.findIndex(column => column.kind === 'period' || column.kind === 'hijri_year');
  const dimension = table.columns.findIndex(column => column.kind === 'dimension');
  const numeric = table.columns.map((column, index) => ({ column, index })).filter(item => item.column.kind === 'numeric');
  if (period >= 0 && numeric.length === 1) {
    const values = table.previewRows.slice(1).map(row => Number(normalNumber(row[numeric[0].index] ?? ''))).filter(Number.isFinite);
    const periods = unique(table.previewRows.slice(1).map(row => row[period] ?? ''));
    if (values.length >= 2 && periods.length >= 2) return <MiniLine values={values} label={numeric[0].column.labelEn} />;
  }
  if (dimension >= 0 && numeric.length === 1) {
    const rows = table.previewRows.slice(1).map(row => ({ label: row[dimension] ?? '—', value: Number(normalNumber(row[numeric[0].index] ?? '')) })).filter(item => Number.isFinite(item.value) && item.value >= 0).slice(0, 12);
    const periods = period < 0 ? [] : unique(table.previewRows.slice(1).map(row => row[period] ?? ''));
    if (rows.length >= 2 && periods.length <= 1) return <MiniBars rows={rows} label={numeric[0].column.labelEn} />;
  }
  return <div className="dataset-table-wrap"><table><thead><tr>{table.columns.map(column => <th key={column.key}>{columnLabel(column)}</th>)}</tr></thead><tbody>{table.previewRows.slice(1, 21).map((row, rowIndex) => <tr key={rowIndex}>{table.columns.map((column, columnIndex) => <td key={column.key}>{row[columnIndex] ?? ''}</td>)}</tr>)}</tbody></table></div>;
}

function MiniLine({ values, label }: { values: number[]; label: string }) {
  const low = Math.min(...values); const high = Math.max(...values); const spread = high - low || 1;
  const points = values.map((value, index) => `${(index / (values.length - 1)) * 420},${92 - ((value - low) / spread) * 76}`).join(' ');
  return <div className="dataset-mini-chart"><div><BarChart3 /><strong>{label} over time</strong></div><svg viewBox="0 0 420 105" role="img" aria-label={`${label} trend`}><polyline points={points} /></svg></div>;
}

function MiniBars({ rows, label }: { rows: Array<{ label: string; value: number }>; label: string }) {
  const high = Math.max(...rows.map(row => row.value), 1);
  return <div className="dataset-mini-chart dataset-mini-bars"><div><BarChart3 /><strong>{label} by category</strong></div><div className="dataset-bar-axis"><span>0</span><span>{high.toLocaleString()}</span></div>{rows.map(row => <div className="dataset-bar-row" key={row.label}><span title={row.label}>{row.label}</span><i><b style={{ width: `${(row.value / high) * 100}%` }} /></i><strong>{row.value.toLocaleString()}</strong></div>)}</div>;
}

function normalNumber(value: string) { return value.replace(/[٬,\s]/g, '').replace('٫', '.').replace(/^\((.*)\)$/, '-$1'); }
function unique(values: string[]) { return [...new Set(values)]; }
function columnLabel(column: DatasetColumnProfile) { return column.labelAr ? `${column.labelAr} / ${column.labelEn}` : column.labelEn; }
function levelLabel(level: DatasetAnswer['dataset']['level']) { return ({ l0: 'Registered', l1: 'Available', l2: 'Downloaded', l3: 'Mapped' })[level]; }
