import { useEffect, useRef, useState } from 'react';
import type { CheckCoverageReport, CheckResult, CheckSuite, DataLayer, Disagreement, SourceFreshness, SourceMatrixRow, ValueTrace as ValueTraceData } from '@contracts/index';
import { checkCoverage, freshnessMap, isDesktopRuntime, listCheckResults, listDisagreements, listSuites, resolveDisagreement, runCheckSuite, saveSuite, sourceMatrix, syncPublicSource, traceValue } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';
import { DisagreementCard } from '@/features/reconcile/disagreement-card';
import { SourcePanel } from '@/features/sources/source-panel';
import { ValueTrace } from '@/features/trace/value-trace';
import { ReferenceLinks } from '@/features/reconcile/reference-links';
import { ReferenceAliasReview } from '@/features/reconcile/reference-alias-review';
import { CheckResults } from './check-results';

interface IntegrityWorkbenchProps { scope: string }
export function IntegrityWorkbench({ scope }: IntegrityWorkbenchProps) {
  const [tab, setTab] = useState('checks');
  const [layer, setLayer] = useState<DataLayer>(/^(SEC|LEI|FX|ETIMAD|SANCTIONS):/iu.test(scope) ? 'public' : 'portfolio');
  const [suites, setSuites] = useState<CheckSuite[]>([]);
  const [suiteId, setSuiteId] = useState('quarterly_close');
  const [coverage, setCoverage] = useState<CheckCoverageReport | null>(null);
  const [results, setResults] = useState<CheckResult[]>([]);
  const [freshness, setFreshness] = useState<SourceFreshness[]>([]);
  const [matrix, setMatrix] = useState<SourceMatrixRow[]>([]);
  const [disagreements, setDisagreements] = useState<Disagreement[]>([]);
  const [trace, setTrace] = useState<ValueTraceData | null>(null);
  const [traceId, setTraceId] = useState('');
  const [traceRunId, setTraceRunId] = useState('');
  const traceRequest = useRef(0);
  const [suiteText, setSuiteText] = useState('');
  const [revision, setRevision] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  useEffect(() => {
    const refresh = () => setRevision((value) => value + 1);
    window.addEventListener('workbench-data-changed', refresh);
    return () => window.removeEventListener('workbench-data-changed', refresh);
  }, []);

  useEffect(() => {
    traceRequest.current += 1;
    setError(null); setResults([]); setCoverage(null); setTrace(null); setTraceId(''); setTraceRunId('');
    return () => { traceRequest.current += 1; };
  }, [scope, layer]);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    setError(null);
    const reload = async () => {
      const loaded = await Promise.allSettled([listSuites({ portfolio: scope, periods: 4 }, layer), checkCoverage(scope, layer), freshnessMap(layer), sourceMatrix(null, layer), listDisagreements(null, layer)]);
      if (!active) return;
      const [suites, coverage, freshness, matrix, disagreements] = loaded;
      if (suites.status === 'fulfilled') setSuites(suites.value);
      if (coverage.status === 'fulfilled') {
        setCoverage(coverage.value);
        if (coverage.value.checkRunId) {
          try { const results = await listCheckResults(coverage.value.checkRunId, layer); if (active) setResults(results); }
          catch (error) { if (active) setError(errorMessage(error)); }
        }
      }
      if (!active) return;
      if (freshness.status === 'fulfilled') setFreshness(freshness.value);
      if (matrix.status === 'fulfilled') setMatrix(matrix.value);
      if (disagreements.status === 'fulfilled') setDisagreements(disagreements.value);
      const failed = loaded.find((item) => item.status === 'rejected');
      if (failed?.status === 'rejected') setError(errorMessage(failed.reason));
    };
    void reload();
    return () => { active = false; };
  }, [scope, layer, revision]);

  async function perform(operation: () => Promise<void>) {
    if (busy) return;
    setBusy(true); setError(null); setNotice(null);
    try { await operation(); setRevision((value) => value + 1); }
    catch (error) { setError(errorMessage(error)); }
    finally { setBusy(false); }
  }
  const selectedSuite = suites.find((suite) => suite.id === suiteId);
  function inspect(id: string, runId: string | null = null) {
    if (busy) return;
    const request = ++traceRequest.current;
    const selected = runId?.trim() || null;
    setTraceId(id.trim()); setTraceRunId(selected ?? ''); setTrace(null); setTab('trace');
    void perform(async () => {
      const loaded = await traceValue(id.trim(), layer, selected);
      if (request === traceRequest.current) setTrace(loaded);
    });
  }
  if (!isDesktopRuntime()) return null;
  return <details className="integrity-workbench" open>
    <summary>Integrity workbench · {coverage?.state.replaceAll('_', ' ') ?? 'Loading coverage'}</summary>
    <div className="integrity-actions"><nav aria-label="Integrity views">{['checks', 'sources', 'reconciliation', 'trace'].map((name) => <button key={name} className={tab === name ? 'quiet-button active' : 'quiet-button'} type="button" onClick={() => setTab(name)}>{name}</button>)}</nav>
      <label>Data<select value={layer} disabled={busy} onChange={(event) => { setLayer(event.target.value as DataLayer); setCoverage(null); setResults([]); setTrace(null); }}><option value="portfolio">Portfolio</option><option value="public">Public reference</option></select></label>
    </div>
    {error && <p role="alert">{error}</p>}{notice && <p role="status">{notice}</p>}
    {tab === 'checks' && <>
      <div className="integrity-actions"><label>Check suite<select value={suiteId} onChange={(event) => setSuiteId(event.target.value)}>{suites.map((suite) => <option value={suite.id} key={suite.id}>{suite.title}</option>)}</select></label>
        <button className="quiet-button" type="button" disabled={busy || !selectedSuite} onClick={() => void perform(async () => { if (!selectedSuite) return; const run = await runCheckSuite(selectedSuite, layer); setResults(run.outcome.results); setNotice(`Snapshot ${run.snapshotFingerprint} · ${run.status}`); })}>{busy ? 'Checking…' : 'Run checks'}</button>
      </div>
      {coverage && <p>{coverage.coverage.confirmed} confirmed · {coverage.coverage.contradicted} contradicted · {coverage.coverage.unsupported} unsupported · {coverage.coverage.not_checked} not checked{coverage.checkedAt ? ` · checked ${coverage.checkedAt}` : ' · never checked'}</p>}
      {coverage?.reason && <p className="source-warning">{coverage.reason}</p>}
      <CheckResults results={results} layer={layer} />
      <details><summary>Custom suite</summary><button className="quiet-button" type="button" disabled={!selectedSuite} onClick={() => setSuiteText(JSON.stringify({ ...selectedSuite, id: 'custom_suite' }, null, 2))}>Copy selected suite</button>
        <textarea aria-label="Custom check suite JSON" value={suiteText} onChange={(event) => setSuiteText(event.target.value)} spellCheck={false} />
        <button className="quiet-button" type="button" disabled={busy || !suiteText.trim()} onClick={() => void perform(async () => { const payload: unknown = JSON.parse(suiteText); const saved = await saveSuite(payload as CheckSuite, layer); setSuiteId(saved.id); setNotice('Suite validated and saved.'); })}>Validate and save</button>
      </details>
    </>}
    {tab === 'sources' && <SourcePanel freshness={freshness} matrix={matrix} busy={busy} onSync={(source, query) => void perform(async () => { const synced = await syncPublicSource(source, query); setLayer('public'); setNotice(synced.check.notCheckedReason ?? `${synced.claimCount} public claims cached`); })} />}
    {tab === 'reconciliation' && <>{layer === 'portfolio' && <ReferenceLinks scope={scope} onChanged={() => setRevision((value) => value + 1)} />}{!disagreements.length && <p>No current disagreements are recorded. Check coverage before treating the data as clean.</p>}{disagreements.map((disagreement) => <DisagreementCard layer={layer} key={disagreement.id} disagreement={disagreement} busy={busy} onTrace={inspect} onResolve={(decision) => void perform(async () => { await resolveDisagreement(decision, layer); setNotice('Analyst decision recorded; original source claims are retained.'); })} />)}</>}
    {tab === 'reconciliation' && <ReferenceAliasReview layer={layer} onChanged={() => setRevision((value) => value + 1)} />}
    {tab === 'trace' && <><div className="integrity-actions"><label>Claim identifier<input value={traceId} onChange={(event) => setTraceId(event.target.value)} /></label><label>Saved run (optional)<input value={traceRunId} onChange={(event) => setTraceRunId(event.target.value)} placeholder="Check or workflow ID" /></label><button className="quiet-button" type="button" disabled={busy || !traceId.trim()} onClick={() => inspect(traceId, traceRunId)}>Trace value</button></div><ValueTrace trace={trace} layer={layer} busy={busy} onSelectRun={(id) => inspect(trace?.claim.id ?? traceId, id)} /></>}
  </details>;
}
