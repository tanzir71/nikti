import type { DataLayer, ValueTrace as ValueTraceData } from '@contracts/index';
import { CitationEvidence } from '@/features/evidence/citation-evidence';
interface ValueTraceProps { trace: ValueTraceData | null; layer: DataLayer; busy?: boolean; onSelectRun?: (id: string | null) => void }
export function ValueTrace({ trace, layer, busy = false, onSelectRun }: ValueTraceProps) {
  if (!trace) return <p>Choose a claim to inspect its source, citation, and resolution.</p>;
  return <article className="value-trace">
    <strong>{trace.claim.entityId} · {trace.claim.modelId} · {trace.claim.period}</strong>
    <dl><dt>Value</dt><dd>{trace.claim.value} {trace.claim.unit} · scale {trace.claim.scale ?? 'unspecified'}</dd>
      <dt>Source</dt><dd>{trace.claim.sourceId} · {trace.claim.authority} · {trace.claim.provenance}</dd>
      <dt>Source as of</dt><dd>{trace.claim.recordAsOf}</dd><dt>Fetched</dt><dd>{trace.claim.fetchedAt}</dd>
      <dt>Record</dt><dd>{trace.claim.citation.backendRecordId}</dd><dt>Document / page</dt><dd>{trace.claim.citation.documentId} · {trace.claim.citation.page}</dd>
      <dt>Resolution</dt><dd>{trace.resolution.method} · {trace.resolution.value ?? 'No value selected'}</dd>
      <dt>Evidence selection</dt><dd>{trace.selectedCheckRunId ? `Saved check ${trace.selectedCheckRunId}` : 'Current source observations'}</dd>
      {trace.workflowRunId && <><dt>Workflow</dt><dd>{trace.workflowRunId}</dd></>}
      {trace.snapshotFingerprint && <><dt>Snapshot binding</dt><dd>{trace.snapshotFingerprint}</dd></>}
      <dt>Checked in</dt><dd>{trace.checkRunIds.length ? trace.checkRunIds.map((id) => onSelectRun ? <button className="quiet-button" type="button" key={id} disabled={busy} onClick={() => onSelectRun(id)} aria-label={`View run ${id}`}>{id}</button> : <span key={id}>{id} </span>) : 'No check snapshot references this claim'}</dd>
    </dl>
    {trace.selectedCheckRunId && onSelectRun && <button className="quiet-button" type="button" disabled={busy} onClick={() => onSelectRun(null)}>Use current evidence</button>}
    {trace.sourceUrl && /^https:\/\//u.test(trace.sourceUrl) && <p>Source: {trace.sourceUrl}</p>}
    <CitationEvidence citation={trace.claim.citation} layer={layer} />
    <details><summary>Source fields retained during normalization</summary><pre>{JSON.stringify(trace.claim.extra, null, 2)}</pre></details>
  </article>;
}
