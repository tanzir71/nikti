import { useEffect, useState } from 'react';
import type { DataLayer, Disagreement, FactClaim, ResolutionDecision } from '@contracts/index';
import { traceValue } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';
import { CitationEvidence } from '@/features/evidence/citation-evidence';
import { CurrencyComparisonEvidence } from './currency-comparison-evidence';

interface DisagreementCardProps {
  layer: DataLayer;
  disagreement: Disagreement;
  busy: boolean;
  onResolve: (decision: ResolutionDecision) => void;
  onTrace: (id: string) => void;
}
export function DisagreementCard({ disagreement, layer, busy, onResolve, onTrace }: DisagreementCardProps) {
  const [selected, setSelected] = useState('');
  const [reason, setReason] = useState('');
  const [loadedClaims, setClaims] = useState<FactClaim[]>([]);
  const [error, setError] = useState<string | null>(null);
  const firstClaim = disagreement.claimIds[0];
  const comparison = disagreement.currencyComparison;
  const isCurrencyComparison = !!comparison;
  const claims = comparison ? [comparison.left, comparison.right] : loadedClaims;
  const canSelect = !comparison || !!comparison.projection;
  useEffect(() => {
    let active = true;
    setClaims([]); setError(null); setSelected(''); setReason('');
    if (firstClaim && !isCurrencyComparison) void traceValue(firstClaim, layer).then((trace) => { if (active) setClaims(trace.resolution.claims); }).catch((error: unknown) => { if (active) setError(errorMessage(error)); });
    return () => { active = false; };
  }, [firstClaim, layer, disagreement.id, isCurrencyComparison]);
  return <article className="disagreement-card">
    <strong>{disagreement.entityId} · {disagreement.modelId} · {disagreement.period}</strong>
    <p>{disagreement.status} · {disagreement.reason} · spread {disagreement.spread ?? 'not comparable'} · {disagreement.currency} · {disagreement.basis}</p>
    {error && <p role="alert">Source claims could not be loaded: {error}</p>}
    {!!claims.length && <div className="integrity-table-scroll"><table className="terminal-result-table">
      <thead><tr><th>Source / authority</th><th>Original value</th><th>Currency</th><th>Unit / scale</th><th>As of</th><th>Citation</th><th>Decision</th></tr></thead>
      <tbody>{claims.map((claim) => <tr key={claim.id}><td>{claim.sourceId} · {claim.authority}</td><td>{claim.value}</td><td>{claim.currency}</td><td>{claim.unit ?? 'Unspecified'} · {claim.scale ?? 'Unspecified'}</td><td>{claim.recordAsOf}</td><td><CitationEvidence citation={claim.citation} layer={layer} /></td><td><button type="button" className="quiet-button" disabled={busy || !canSelect} onClick={() => setSelected(claim.id)}>{selected === claim.id ? 'Selected' : 'Select this claim'}</button></td></tr>)}</tbody>
    </table></div>}
    {comparison && <CurrencyComparisonEvidence comparison={comparison} layer={layer} />}
    <div className="integrity-actions"><label>Selected claim<select value={selected} onChange={(event) => setSelected(event.target.value)} disabled={busy || !canSelect}>
      <option value="">Acknowledge without choosing a value</option>
      {canSelect && disagreement.claimIds.map((id) => <option value={id} key={id}>{id}</option>)}
    </select></label><button className="quiet-button" type="button" disabled={!selected || busy} onClick={() => onTrace(selected)}>Inspect selected claim</button></div>
    <label>Decision reason<textarea value={reason} maxLength={2000} onChange={(event) => setReason(event.target.value)} placeholder="Explain why this source claim is appropriate, or why the difference is acknowledged." /></label>
    <button className="quiet-button" type="button" disabled={busy || !reason.trim() || (!!selected && !canSelect)} onClick={() => onResolve({ disagreementId: disagreement.id, selectedClaimId: selected || null, reason })}>
      {selected ? 'Record source selection' : 'Acknowledge difference'}
    </button>
    {!selected && <small>Acknowledging keeps the value unresolved. Select a claim before including the value in a report.</small>}
    {comparison && <small>This decision applies to the cited currency comparison. Both original source claims are retained. Refresh results or rerun checks after resolving.</small>}
    {disagreement.decidedBy && <p>{disagreement.decidedBy} · {disagreement.decidedAt} · {disagreement.decisionReason}</p>}
  </article>;
}
