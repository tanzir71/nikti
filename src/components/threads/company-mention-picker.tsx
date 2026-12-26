import { useEffect, useState } from 'react';

import { isDesktopRuntime, listResearchCompanies } from '@/lib/ipc';

interface MentionCompany {
  id: string;
  name: string;
  cached: boolean;
}

export function CompanyMentionPicker({ query, onSelect }: { query: string; onSelect: (company: MentionCompany) => void }) {
  const [companies, setCompanies] = useState<MentionCompany[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    const timer = window.setTimeout(() => {
      setLoading(true);
      void listResearchCompanies(query, 0, 8)
        .then((page) => { if (active) setCompanies(page.companies); })
        .catch(() => { if (active) setCompanies([]); })
        .finally(() => { if (active) setLoading(false); });
    }, 250);
    return () => { active = false; window.clearTimeout(timer); };
  }, [query]);

  return (
    <div className="company-mention-picker" role="listbox" aria-label="Companies">
      <header><strong>{query ? 'Companies' : 'Suggested'}</strong><small>{loading ? 'Searching…' : `${companies.length} available`}</small></header>
      {companies.map((company) => <button type="button" role="option" aria-selected={false} key={company.id} onMouseDown={(event) => event.preventDefault()} onClick={() => onSelect(company)}><span><strong>{company.name}</strong><small>{company.cached ? 'Available offline' : 'May need data'}</small></span><em>@</em></button>)}
      {!loading && companies.length === 0 && <p>No matching company in the local catalog.</p>}
    </div>
  );
}

export function mentionFragment(value: string, cursor = value.length) {
  const before = value.slice(0, cursor);
  const at = before.lastIndexOf('@');
  if (at < 0 || (at > 0 && !/\s/u.test(before[at - 1]))) return null;
  const query = before.slice(at + 1);
  if (query.includes('\n') || query.length > 80) return null;
  return { at, cursor, query };
}
