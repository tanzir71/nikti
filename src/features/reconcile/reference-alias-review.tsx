import { useEffect, useState } from 'react';
import type { DataLayer, ReferenceAliasCandidate } from '@contracts/index';
import { adoptReferenceAlias, listReferenceAliasCandidates, reviewReferenceAlias } from '@/lib/ipc';
import { CitationEvidence } from '@/features/evidence/citation-evidence';
import { errorMessage } from '@/features/shared/utils';

interface ReferenceAliasReviewProps { layer: DataLayer; onChanged: () => void }
export function ReferenceAliasReview({ layer, onChanged }: ReferenceAliasReviewProps) {
  const [open, setOpen] = useState(false);
  const [candidates, setCandidates] = useState<ReferenceAliasCandidate[]>([]);
  const [selected, setSelected] = useState('');
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    let active = true;
    void listReferenceAliasCandidates().then((value) => { if (active) setCandidates(value); }).catch((error: unknown) => { if (active) setMessage(errorMessage(error)); });
    return () => { active = false; };
  }, [open]);
  const candidate = candidates.find((item) => item.id === selected);
  async function decide(action: 'approve' | 'reject' | 'adopt') {
    if (!candidate || busy || !reason.trim()) return;
    setBusy(true); setMessage(null);
    try {
      if (action === 'adopt') {
        const entity = await adoptReferenceAlias(candidate.id, reason);
        setMessage(`Alias adopted for ${entity}. The analyst and reason are recorded.`);
      } else {
        await reviewReferenceAlias(candidate.id, action === 'approve', reason);
        setMessage(`Public alias ${action === 'approve' ? 'approved' : 'rejected'}.`);
      }
      setCandidates(await listReferenceAliasCandidates()); setReason(''); onChanged();
    } catch (error) { setMessage(errorMessage(error)); }
    finally { setBusy(false); }
  }
  return <details onToggle={(event) => setOpen(event.currentTarget.open)}>
    <summary>Public alias review</summary>
    <p>Review names published by public sources. To use an approved name in the portfolio, first record its public identity link, then adopt the alias.</p>
    {message && <p role="status">{message}</p>}
    {!candidates.length && <p>No cached alias candidates are loaded. Fetch a GLEIF record that publishes other legal names.</p>}
    {!!candidates.length && <>
      <div className="integrity-actions">
        <label>Alias candidate<select value={selected} disabled={busy} onChange={(event) => setSelected(event.target.value)}><option value="">Select a candidate</option>{candidates.map((item) => <option key={item.id} value={item.id}>{item.alias} → {item.entityName} · {item.status}</option>)}</select></label>
        <label>Alias review reason<input value={reason} onChange={(event) => setReason(event.target.value)} maxLength={2000} /></label>
        <button className="quiet-button" type="button" disabled={busy || !reason.trim() || candidate?.status !== 'pending'} onClick={() => void decide('approve')}>Approve public alias</button>
        <button className="quiet-button" type="button" disabled={busy || !reason.trim() || candidate?.status !== 'pending'} onClick={() => void decide('reject')}>Reject alias</button>
        {layer === 'portfolio' && <button className="quiet-button" type="button" disabled={busy || !reason.trim() || candidate?.status !== 'approved'} onClick={() => void decide('adopt')}>Adopt linked portfolio alias</button>}
      </div>
      {candidate && <><p>{candidate.entityId} · {candidate.sourceId} · {candidate.status}{candidate.decidedBy ? ` · ${candidate.decidedBy}` : ''}</p><CitationEvidence citation={candidate.citation} layer="public" /></>}
      {candidates.length === 500 && <p>Showing the first 500 candidates, with pending reviews first.</p>}
    </>}
  </details>;
}
