import { useEffect, useState } from 'react';
import type { ReferenceLink } from '@contracts/index';
import { linkReferenceEntity, listReferenceLinks, refreshReferenceLinks } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';

export function ReferenceLinks({ scope, onChanged }: { scope: string; onChanged: () => void }) {
  const [links, setLinks] = useState<ReferenceLink[]>([]);
  const [entityId, setEntityId] = useState(scope === 'Portfolio' ? '' : scope);
  const [publicId, setPublicId] = useState('');
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void listReferenceLinks().then((value) => { if (active) setLinks(value); }).catch((error: unknown) => { if (active) setMessage(errorMessage(error)); });
    return () => { active = false; };
  }, []);
  async function perform(link: boolean) {
    if (busy) return;
    setBusy(true); setMessage(null);
    try {
      if (link) await linkReferenceEntity({ entityId, publicId, reason });
      const count = await refreshReferenceLinks();
      setLinks(await listReferenceLinks());
      setMessage(`${count} cited public claims copied locally. Run checks to review agreement and missing dimensions.`);
      onChanged();
    } catch (error) { setMessage(errorMessage(error)); }
    finally { setBusy(false); }
  }
  return <details>
    <summary>Public identity links · {links.length}</summary>
    <p>Fetch the public record in Sources, then confirm its portfolio identity. This local decision retains original values, dates and citations.</p>
    <div className="integrity-actions">
      <label>Portfolio entity ID<input value={entityId} onChange={(event) => setEntityId(event.target.value)} /></label>
      <label>Public identifier<input placeholder="SEC:AAPL or LEI:…" value={publicId} onChange={(event) => setPublicId(event.target.value)} /></label>
      <label>Identity evidence and reason<input value={reason} onChange={(event) => setReason(event.target.value)} maxLength={2000} /></label>
      <button type="button" className="quiet-button" disabled={busy || !entityId.trim() || !publicId.trim() || !reason.trim()} onClick={() => void perform(true)}>Record identity link</button>
      <button type="button" className="quiet-button" disabled={busy || !links.length} onClick={() => void perform(false)}>Refresh linked evidence</button>
    </div>
    {message && <p role="status">{message}</p>}
    {links.map((link) => <p key={link.id}>{link.entityId} ↔ {link.publicId} · {link.publicName} · {link.sourceId} · {link.actor} · {new Date(link.decidedAt * 1000).toISOString()} · {link.reason}</p>)}
  </details>;
}
