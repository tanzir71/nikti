import type { ResearchCompany } from '@contracts/index';
import { Check, Search, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { listResearchCompanies } from '@/lib/ipc';

export function PeerPickerDialog({
  entityId,
  onClose,
  onConfirm,
}: {
  entityId: string;
  onClose: () => void;
  onConfirm: (peers: ResearchCompany[]) => Promise<void> | void;
}) {
  const [query, setQuery] = useState('');
  const [companies, setCompanies] = useState<ResearchCompany[]>([]);
  const [selected, setSelected] = useState<ResearchCompany[]>([]);
  const [loading, setLoading] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const timer = window.setTimeout(() => {
      setLoading(true);
      setError(null);
      void listResearchCompanies(query, 0, 40)
        .then((page) => {
          if (active) setCompanies(page.companies.filter((company) => company.id !== entityId));
        })
        .catch((reason: unknown) => {
          if (active) setError(reason instanceof Error ? reason.message : String(reason));
        })
        .finally(() => { if (active) setLoading(false); });
    }, query ? 180 : 0);
    return () => { active = false; window.clearTimeout(timer); };
  }, [entityId, query]);

  const selectedIds = useMemo(() => new Set(selected.map((company) => company.id)), [selected]);

  function toggle(company: ResearchCompany) {
    setSelected((current) => current.some((item) => item.id === company.id)
      ? current.filter((item) => item.id !== company.id)
      : [...current, company].slice(0, 8));
  }

  async function confirm() {
    if (selected.length < 2 || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      await onConfirm(selected);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setSubmitting(false);
    }
  }

  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={onClose}>
      <section className="dialog peer-picker-dialog" role="dialog" aria-modal="true" aria-labelledby="peer-picker-title" onMouseDown={(event) => event.stopPropagation()}>
        <header>
          <div><small>Unlock comparison</small><h2 id="peer-picker-title">Pick companies to compare</h2><p>Select at least two peers. You can review the generated plan before anything runs.</p></div>
          <button type="button" className="icon-button" aria-label="Close peer picker" onClick={onClose}><X /></button>
        </header>
        <label className="peer-picker-search"><Search /><input type="search" value={query} placeholder="Search name or alias…" onChange={(event) => setQuery(event.target.value)} autoFocus /></label>
        {selected.length > 0 && <div className="peer-picker-selected" aria-label="Selected peers">{selected.map((company) => <button type="button" key={company.id} onClick={() => toggle(company)}>{company.name}<X /></button>)}</div>}
        <div className="peer-picker-list" role="listbox" aria-multiselectable="true" aria-busy={loading}>
          {companies.map((company) => {
            const active = selectedIds.has(company.id);
            return <button type="button" role="option" aria-selected={active} key={company.id} onClick={() => toggle(company)}><span><strong>{company.name}</strong><small>{company.cached ? 'Available offline' : 'May need data'}</small></span>{active && <Check />}</button>;
          })}
          {!loading && companies.length === 0 && !error && <p>No matching companies are available in the local catalog.</p>}
          {loading && <p role="status">Loading companies…</p>}
          {error && <p role="alert">{error}</p>}
        </div>
        <footer><span>{selected.length} selected · choose at least two</span><button type="button" className="quiet-button" onClick={onClose}>Cancel</button><button type="button" className="primary-button" disabled={selected.length < 2 || submitting} onClick={() => void confirm()}>{submitting ? 'Preparing…' : 'Review plan'}</button></footer>
      </section>
    </div>
  );
}
