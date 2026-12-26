import { appEvent } from '@/brand';
import type { ResearchCompanyPage } from '@contracts/index';
import { useEffect, useState } from 'react';
import { listResearchCompanies } from '@/lib/ipc';

export function CompanyCatalog() {
  const [search, setSearch] = useState('');
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<ResearchCompanyPage | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(null);
    const timer = window.setTimeout(() => {
      void listResearchCompanies(search, offset).then((result) => {
        if (active) setPage(result);
      }).catch((reason: unknown) => {
        if (active) setError(reason instanceof Error ? reason.message : String(reason));
      }).finally(() => { if (active) setLoading(false); });
    }, search ? 150 : 0);
    return () => { active = false; window.clearTimeout(timer); };
  }, [search, offset]);

  return (
    <section className="company-catalog" aria-label="Research company catalog" aria-busy={loading}>
      <label>Find a company<input type="search" value={search} maxLength={160} placeholder="Name or alias…" onChange={(event) => { setSearch(event.target.value); setOffset(0); }} /></label>
      {error ? <p role="alert">{error}</p> : page ? <>
        <div className="company-catalog-rows">{page.companies.map((company) => (
          <button type="button" key={company.id} disabled={loading} onClick={() => window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: `What evidence is available for ${company.name}?` }))}>
            <strong>{company.name}</strong><span>{company.cached ? 'Cached · available offline' : company.status === 'error' || company.status === 'unavailable' ? 'Not cached · sync needs attention' : 'Not cached · awaiting sync'}</span>
          </button>
        ))}</div>
        {page.matched === 0 ? <p>No companies match this search.</p> : <footer>
          <span>{page.offset + 1}–{Math.min(page.offset + page.limit, page.matched)} of {page.matched}</span>
          <button type="button" disabled={loading || offset === 0} onClick={() => setOffset((value) => Math.max(0, value - 20))}>Previous</button>
          <button type="button" disabled={loading || offset + page.limit >= page.matched} onClick={() => setOffset((value) => value + 20)}>Next</button>
        </footer>}
      </> : <p role="status">Loading company catalog…</p>}
    </section>
  );
}
