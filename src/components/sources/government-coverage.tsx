import { useEffect, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { controlGovernmentDiscovery, getGovernmentCoverage, getGovernmentDiscoveryJobs, type DiscoveryJobStatus, type GovernmentCoverage as Coverage } from '@/lib/ipc';
import { errorMessage } from '@/components/data-library/explore/source-utils';

interface GovernmentCoverageProps { offline: boolean; revision: number }
export function GovernmentCoverage({ offline, revision }: GovernmentCoverageProps) {
  const [coverage, setCoverage] = useState<Coverage | null>(null);
  const [query, setQuery] = useState('');
  const [tick, setTick] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [jobPublisher, setJobPublisher] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    const load = () => { void getGovernmentCoverage().then(value => { if (active) setCoverage(value); }).catch(value => { if (active) setError(errorMessage(value)); }); };
    load(); const timer = window.setInterval(load, 15000);
    return () => { active = false; window.clearInterval(timer); };
  }, [revision, tick]);
  async function control(id: string | null, action: 'pause' | 'resume' | 'refresh') {
    setBusy(true); setError(null);
    try { await controlGovernmentDiscovery(id, action); setTick(value => value + 1); }
    catch (value) { setError(errorMessage(value)); }
    finally { setBusy(false); }
  }
  const publishers = coverage?.publishers.filter(p => (p.nameEn + p.nameAr + p.id + p.kind).toLowerCase().includes(query.trim().toLowerCase())) ?? [];
  return <details className="sources-panel government-coverage"><summary>Government publisher coverage{coverage ? ' · ' + coverage.publishers.length + ' registered' : ''}</summary>
    <p>{coverage?.directoryComplete ? 'Verified national-directory snapshot' : 'National directory coverage is incomplete.'} {coverage?.directoryMessage}</p>
    <div className="source-preview-actions"><button type="button" className="quiet-button" disabled={busy} onClick={() => void control(null, 'pause')}>Pause discovery</button><button type="button" className="quiet-button" disabled={busy || offline} onClick={() => void control(null, 'resume')}>Resume discovery</button><button type="button" className="quiet-button" onClick={() => void openUrl('https://my.gov.sa/en/agencies')}>Official directory</button></div>
    <p className="source-results-caption">{offline ? 'Offline · No new requests' : 'Weekly refresh while open · Up to 500 listing pages / 10 minutes per session · Downloads on demand'}</p>
    <label className="source-browser-search"><input aria-label="Find government publisher" value={query} onChange={event => setQuery(event.target.value)} placeholder="Find a ministry, authority, university or other body" /></label>
    {error && <p role="alert" className="sources-error">{error}</p>}
    <div className="government-publisher-list">{publishers.map(p => {
      const official = p.routes.find(route => route.url.startsWith('https://') && !['api', 'via', 'paid'].includes(route.kind))?.url;
      const evidence = p.evidenceUrl.startsWith('https://') ? p.evidenceUrl : null;
      return <article key={p.id}><div><strong dir="auto">{p.nameEn}</strong><small dir="auto">{p.nameAr} · {p.kind}</small><small>{p.paused ? 'Paused' : p.state.replaceAll('_', ' ')} · {p.pending} pending pages · {p.datasets} datasets · {p.publications} publications</small><small>{p.lastAttemptAt ? 'Last attempt: ' + p.lastAttemptAt : 'Not checked on this device'}</small>{p.findings.map(finding => <small key={finding}>Unresolved finding: {finding}</small>)}{p.message && <p>{p.message}</p>}</div><div>{(official || evidence) && <button type="button" className="quiet-button" onClick={() => void openUrl((official || evidence)!)}>{official ? 'Official site' : 'Directory evidence'}</button>}<button type="button" className="quiet-button" onClick={() => setJobPublisher(p.id)}>Discovery details</button>{official && <button type="button" className="quiet-button" disabled={busy || offline} onClick={() => void control(p.id, 'refresh')}>Refresh publisher</button>}<button type="button" className="quiet-button" disabled={busy || (p.paused && offline)} onClick={() => void control(p.id, p.paused ? 'resume' : 'pause')}>{p.paused ? 'Resume' : 'Pause'}</button></div></article>;
    })}</div>
    {jobPublisher && <DiscoveryDetails key={jobPublisher} publisherId={jobPublisher} revision={revision + tick} onClose={() => setJobPublisher(null)} />}
    {!publishers.length && <p>No publishers match.</p>}
  </details>;
}
interface DiscoveryDetailsProps { publisherId: string; revision: number; onClose: () => void }
function DiscoveryDetails({ publisherId, revision, onClose }: DiscoveryDetailsProps) {
  const [status, setStatus] = useState<DiscoveryJobStatus | null>(null);
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    const load = () => { void getGovernmentDiscoveryJobs(publisherId, offset).then(value => { if (active) { setStatus(value); setError(null); } }).catch(value => { if (active) setError(errorMessage(value)); }); };
    load(); const timer = window.setInterval(load, 15000);
    return () => { active = false; window.clearInterval(timer); };
  }, [publisherId, offset, revision]);
  return <section aria-label="Publisher discovery details" className="source-asset-preview">
    <button type="button" className="quiet-button" onClick={onClose}>Close discovery details</button>
    <h4>{publisherId} · Discovery attempts</h4>
    {error && <p role="alert" className="sources-error">{error}</p>}
    {status ? <><p>Pass {status.generation} · {status.paused ? 'Paused · ' : ''}{status.pending} pending · {status.running} active · {status.completed} completed · {status.failed} failed listings</p>
      {status.attempts.map(attempt => <section key={attempt.id}><small>{attempt.outcome} · Pass {attempt.generation} · {attempt.startedAt}</small><p>{attempt.url}</p>{attempt.message && <p>{attempt.message}</p>}</section>)}
      {!status.total && <p>Not checked on this device. Registered websites are not ingested content.</p>}
      {status.total > 10 && <nav className="source-pagination" aria-label="Discovery attempt pages"><span>{offset + 1}–{Math.min(offset + 10, status.total)} of {status.total}</span><button type="button" className="quiet-button" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - 10))}>Previous</button><button type="button" className="quiet-button" disabled={offset + 10 >= status.total} onClick={() => setOffset(offset + 10)}>Next</button></nav>}
    </> : !error && <p role="status">Reading discovery checkpoints…</p>}
  </section>;
}
