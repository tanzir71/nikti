import { useState } from 'react';
import type { SourceFreshness, SourceMatrixRow, SourceQuery } from '@contracts/index';
interface SourcePanelProps {
  freshness: SourceFreshness[];
  matrix: SourceMatrixRow[];
  busy: boolean;
  onSync: (source: string, query: SourceQuery) => void;
}
export function SourcePanel({ freshness, matrix, busy, onSync }: SourcePanelProps) {
  const [source, setSource] = useState('ecb_fx');
  const [entity, setEntity] = useState('');
  const [offline, setOffline] = useState(false);
  const [historical, setHistorical] = useState(false);
  const [startDate, setStartDate] = useState('');
  const [endDate, setEndDate] = useState('');
  const useDates = source === 'ecb_fx' && historical;
  const missingDates = useDates && (!startDate || !endDate || !entity.trim() || startDate > endDate);
  return <>
    <div className="integrity-actions"><label>Public source<select value={source} onChange={(event) => setSource(event.target.value)}>
      <option value="ecb_fx">ECB exchange rates</option><option value="gleif">GLEIF register</option><option value="sec_edgar">SEC EDGAR</option><option value="etimad">Etimad awards</option><option value="opensanctions">OpenSanctions</option>
    </select></label><label>{useDates ? 'Quote currencies' : 'Entity'}<input value={entity} onChange={(event) => setEntity(event.target.value)} placeholder={useDates ? 'USD,GBP' : source === 'gleif' ? 'Twenty-character LEI' : source === 'sec_edgar' ? 'Ticker or CIK' : 'Optional source identifier'} /></label>
      {source === 'ecb_fx' && <label><input type="checkbox" checked={historical} onChange={(event) => setHistorical(event.target.checked)} /> Historical rates</label>}
      {useDates && <><label>From<input type="date" min="2001-01-01" value={startDate} onChange={(event) => setStartDate(event.target.value)} /></label><label>Through<input type="date" min={startDate || '2001-01-01'} value={endDate} onChange={(event) => setEndDate(event.target.value)} /></label></>}
      <label><input type="checkbox" checked={offline} onChange={(event) => setOffline(event.target.checked)} /> Use offline cache</label>
      <button className="quiet-button" type="button" disabled={busy || missingDates} onClick={() => onSync(source, { entity: entity || null, forceRefresh: !offline, offline, ...(useDates ? { startDate, endDate } : {}) })}>{busy ? 'Working…' : 'Sync public source'}</button>
    </div>
    <div className="integrity-table-scroll"><table className="terminal-result-table"><thead><tr><th>Source</th><th>Authority</th><th>Freshness</th><th>As of</th><th>Max age</th><th>Availability</th></tr></thead>
      <tbody>{freshness.map((row) => <tr key={row.source.id}><td>{row.source.displayName}</td><td>{row.source.authority}</td><td>{row.state.replaceAll('_', ' ')}</td><td>{row.source.recordAsOf ?? 'Never fetched'}</td><td>{row.maxAgeDays} days</td><td>{row.reason ?? 'Configured'}</td></tr>)}</tbody></table></div>
    <details><summary>Model coverage · {matrix.length} declared combinations</summary><div className="integrity-table-scroll"><table className="terminal-result-table"><thead><tr><th>Source</th><th>Model</th><th>Claims</th><th>As of</th></tr></thead><tbody>{matrix.map((row) => <tr key={`${row.source.id}:${row.modelId}:${row.entityId}`}><td>{row.source.id}</td><td>{row.modelId}</td><td>{row.claimCount}</td><td>{row.source.recordAsOf ?? 'Never fetched'}</td></tr>)}</tbody></table></div></details>
  </>;
}
