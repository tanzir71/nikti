import { RefreshCw } from 'lucide-react';
import type { PackStatus } from '@contracts/index';

export function DataLibraryRow({ pack, busy = false, refreshDisabled = false, importDisabled = false, onRefresh, onImport }: { pack: PackStatus; busy?: boolean; refreshDisabled?: boolean; importDisabled?: boolean; onRefresh?: () => void; onImport?: () => void }) {
  const message = hasStoredData(pack) ? pack.message : pack.message?.replace(/;?\s*the last good (?:data|version) remains available\.?/gi, '');
  return <article className="data-library-row">
    <span className={`source-state ${hasStoredData(pack) ? 'ready' : pack.lastAttemptAt === null ? 'unknown' : pack.status}`}><i />{pack.lastAttemptAt === null && !hasStoredData(pack) ? 'Not checked' : hasStoredData(pack) ? 'On this device' : pack.status === 'blocked' ? 'Browser download required' : 'Not downloaded'}</span>
    <div className="data-library-copy" dir="auto"><strong>{pack.titleEn}</strong><p>{statusSentence(pack)}</p>{message && <small>{message}</small>}</div>
    <dl><div><dt>Tier</dt><dd>{pack.tier}</dd></div><div><dt>Publisher as of</dt><dd>{pack.publisherAsOf ?? '—'}</dd></div><div><dt>Last checked</dt><dd>{formatTime(pack.lastAttemptAt)}</dd></div><div><dt>Series</dt><dd>{pack.seriesCount.toLocaleString()}</dd></div></dl>
    {(onRefresh || onImport) && <div className="data-library-actions">{onRefresh && <button className="quiet-button" type="button" disabled={busy || refreshDisabled} onClick={onRefresh}><RefreshCw className={busy ? 'spin' : ''} /> Refresh</button>}{onImport && <button className="quiet-button" type="button" disabled={busy || importDisabled} onClick={onImport}>Import file</button>}</div>}
  </article>;
}

export function statusSentence(pack: PackStatus) {
  const stored = hasStoredData(pack);
  if (pack.lastAttemptAt === null) return stored ? `${pack.observationCount.toLocaleString()} stored records. Updates have not been checked.` : 'No data has been downloaded from this source yet.';
  if (pack.status === 'ready') return stored ? `Current to ${pack.publisherAsOf ?? 'the latest release'} · ${pack.observationCount.toLocaleString()} stored records` : 'The source was checked, but no data is on this device yet.';
  if (pack.status === 'stale') return stored ? `Data through ${pack.publisherAsOf ?? 'the last release'} is on this device. An update may be due.` : 'No data is on this device. Check the source for an update.';
  if (pack.status === 'syncing') return 'Checking the official source now.';
  if (pack.status === 'blocked') return 'This site blocks automated downloads. Download the file in your browser and import it here.';
  if (pack.status === 'drifted') return `The file's layout changed.${stored ? ' Your stored copy remains available.' : ' No data is on this device yet.'}`;
  if (pack.status === 'disabled') return 'Disabled.';
  return `The last check failed.${stored ? ' Your stored copy remains available.' : ' No data is on this device yet.'}`;
}

export function hasStoredData(pack: PackStatus) { return pack.observationCount > 0; }

function formatTime(timestamp: number | null) { return timestamp !== null ? new Date(timestamp * 1000).toLocaleString() : 'Never'; }
