import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type SyntheticEvent,
} from 'react';

import { isDesktopRuntime, listResearchCompanies } from '@/lib/ipc';

interface MentionCompany {
  id: string;
  name: string;
  cached: boolean;
}

type Field = HTMLInputElement | HTMLTextAreaElement;
type Fragment = NonNullable<ReturnType<typeof mentionFragment>>;

export function useCompanyMentions(
  value: string,
  onSelect: (company: MentionCompany, fragment: Fragment) => void,
  disabled = false,
) {
  const id = useId();
  const [cursor, setCursor] = useState<number | null>(null);
  const [index, setIndex] = useState(0);
  const [result, setResult] = useState<{
    query: string;
    rows: MentionCompany[];
  }>();
  const [dismissed, setDismissed] = useState<{ at: number; prefix: string }>();
  const current = useRef<HTMLButtonElement>(null);
  const fragment =
    disabled || cursor === null ? null : mentionFragment(value, cursor);
  const open =
    !!fragment &&
    !(
      dismissed?.at === fragment.at &&
      fragment.query.startsWith(dismissed.prefix)
    );
  const query = open ? fragment?.query : undefined;
  const companies = result?.query === query ? (result?.rows ?? []) : [];
  const loading = query !== undefined && result?.query !== query;
  const selected = companies[index] ? index : 0;

  useEffect(() => {
    if (query === undefined) return;
    if (!isDesktopRuntime()) {
      setResult({ query, rows: [] });
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      void listResearchCompanies(query, 0, 8)
        .then(page => {
          if (active) setResult({ query, rows: page.companies });
        })
        .catch(() => {
          if (active) setResult({ query, rows: [] });
        });
    }, 250);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [query]);

  useEffect(() => {
    current.current?.scrollIntoView?.({ block: 'nearest' });
  }, [selected, query, loading]);

  function track(event: SyntheticEvent<Field>) {
    const field = event.currentTarget;
    const next = field.selectionStart;
    if (next === null || next !== field.selectionEnd) {
      setCursor(null);
      return;
    }
    const part = mentionFragment(field.value, next);
    if (
      !part ||
      !dismissed ||
      part.at !== dismissed.at ||
      !part.query.startsWith(dismissed.prefix)
    ) {
      setDismissed(undefined);
    }
    if (part?.query !== query) setIndex(0);
    setCursor(next);
  }

  function choose(company: MentionCompany) {
    if (!fragment) return;
    setDismissed({ at: fragment.at, prefix: company.name });
    setCursor(null);
    onSelect(company, fragment);
  }

  function keyDown(event: KeyboardEvent<Field>) {
    if (event.nativeEvent.isComposing) return true;
    if (
      !fragment ||
      !open ||
      event.shiftKey ||
      event.altKey ||
      event.metaKey ||
      event.ctrlKey
    )
      return false;
    if (event.key === 'Escape') {
      setDismissed({ at: fragment.at, prefix: fragment.query });
    } else if (event.key === 'Enter' && (loading || companies.length)) {
      if (!loading) choose(companies[selected]);
    } else if (
      companies.length &&
      (event.key === 'ArrowDown' || event.key === 'ArrowUp')
    ) {
      const delta = event.key === 'ArrowDown' ? 1 : -1;
      setIndex((selected + delta + companies.length) % companies.length);
    } else {
      return false;
    }
    event.preventDefault();
    event.stopPropagation();
    return true;
  }

  const field = {
    'aria-autocomplete': 'list' as const,
    'aria-controls': open ? id : undefined,
    'aria-activedescendant':
      open && companies.length ? id + '-' + selected : undefined,
    onSelect: track,
    onBlur: () => setCursor(null),
  };
  const picker = open && (
    <div
      id={id}
      className="company-mention-picker"
      role="listbox"
      aria-label="Companies"
      aria-busy={loading}
    >
      <header>
        <strong>{query ? 'Companies' : 'Suggested'}</strong>
        <small>
          {loading ? 'Searching…' : `${companies.length} available`}
        </small>
      </header>
      {companies.map((company, i) => (
        <button
          type="button"
          id={id + '-' + i}
          key={company.id}
          role="option"
          aria-selected={selected === i}
          tabIndex={-1}
          ref={selected === i ? current : undefined}
          onMouseDown={event => event.preventDefault()}
          onClick={() => choose(company)}
        >
          <span>
            <strong dir="auto">{company.name}</strong>
            <small>
              {company.cached ? 'Available offline' : 'May need data'}
            </small>
          </span>
          <em>@</em>
        </button>
      ))}
      {!loading && companies.length === 0 && (
        <p>No matching company in the local catalog.</p>
      )}
    </div>
  );
  return { field, track, keyDown, picker };
}

export function mentionFragment(value: string, cursor = value.length) {
  const before = value.slice(0, cursor);
  const at = before.lastIndexOf('@');
  if (at < 0 || (at > 0 && !/\s/u.test(before[at - 1]))) return null;
  const query = before.slice(at + 1);
  if (query.includes('\n') || query.length > 80) return null;
  return { at, cursor, query };
}

export function companyMentionPattern(name: string) {
  const literal = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp('(^|\\s)@' + literal + '(?=$|[\\s.,;:!?،؟])', 'gu');
}
