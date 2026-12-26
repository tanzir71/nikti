import { Globe, LockKeyhole, MousePointer2 } from 'lucide-react';
import { useEffect, useRef } from 'react';
import { Button, SearchInput } from '@/ui';

export type FilingLink = {
  url: string;
  title: string;
  issuer?: string;
  kind?: 'page';
  filed?: string;
  size?: string;
};
export function linkSummary(links: FilingLink[]) {
  const pages = links.filter(l => l.kind === 'page').length;
  const files = links.length - pages;
  return [
    files ? files + (files === 1 ? ' PDF link' : ' PDF links') : '',
    pages ? pages + (pages === 1 ? ' page' : ' pages') : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

// Page text is a label only. Keep the full canonical destination separate
// and render neither page markup nor active hyperlinks in the preview.
function displayLabel(text: string) {
  return text
    .replace(/[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu, '')
    .trim();
}

export function filingTitle(link: FilingLink) {
  return (
    displayLabel(link.title) ||
    link.url.split('/').at(-1) ||
    (link.kind === 'page' ? 'Public page' : 'PDF document')
  );
}

// Keep the index into the observed register. The native choice handler
// validates both this index and its address before even showing an approval.
export function visibleFilings(links: FilingLink[], filter: string) {
  const terms = filter.trim().toLowerCase().split(/\s+/);
  return links.flatMap((link, index) => {
    const search = [filingTitle(link), link.issuer, link.filed, link.url]
      .join(' ')
      .toLowerCase();
    return terms.every(term => search.includes(term)) ? [{ link, index }] : [];
  });
}

export type FilingHint = { index: number; reason: string };
export function FilingChoices({
  links,
  filter,
  change,
  hint,
  busy,
  choose,
  limited,
}: {
  links: FilingLink[];
  filter: string;
  change: (filter: string) => void;
  hint?: FilingHint | null;
  busy: boolean;
  choose: (index: number) => void;
  limited?: boolean;
}) {
  const matches = visibleFilings(links, filter);
  const candidate =
    !limited &&
    hint &&
    matches.find(row => row.index === hint.index && row.link.kind !== 'page');
  return (
    <>
      {hint && candidate && (
        <article className="pilot-filing-hint">
          <small>{hint.reason}</small>
          <strong>
            <bdi>{filingTitle(candidate.link)}</bdi>
          </strong>
          {candidate.link.issuer && (
            <bdi>{displayLabel(candidate.link.issuer)}</bdi>
          )}
          <code>
            {[candidate.link.filed, new URL(candidate.link.url).hostname]
              .filter(Boolean)
              .join(' · ')}
          </code>
          <Button
            disabled={busy}
            onClick={event => {
              if (event.isTrusted && document.hasFocus())
                choose(candidate.index);
            }}
          >
            Review PDF
          </Button>
        </article>
      )}
      {links.length > 5 && (
        <div className="pilot-filter">
          <SearchInput
            placeholder="Filter links on this page"
            value={filter}
            onChange={event => change(event.target.value)}
          />
          <small role="status">
            {matches.length
              ? matches.length + ' of ' + links.length + ' links'
              : 'No matches. Clear the filter to see all links.'}
            {limited ? ' · Partial list' : ''}
          </small>
        </div>
      )}
      {matches.map(({ link, index }) => (
        <button
          type="button"
          key={link.url}
          className="pilot-link"
          disabled={busy}
          onClick={event => {
            if (event.isTrusted && document.hasFocus()) choose(index);
          }}
        >
          <bdi>{filingTitle(link)}</bdi>
          {link.issuer && (
            <small>
              <bdi>{displayLabel(link.issuer)}</bdi>
            </small>
          )}
          <small>
            {[link.kind === 'page' ? 'Page' : 'PDF', link.filed, link.size]
              .filter(Boolean)
              .join(' · ')}
          </small>
          <small>
            <bdi dir="ltr">{link.url}</bdi>
          </small>
        </button>
      ))}
    </>
  );
}

export function FilingPreview({
  source,
  heading,
  links,
  selected,
  filter = '',
  hint,
  busy,
  limited,
  choose,
}: {
  source: string;
  heading?: string | null;
  links: FilingLink[];
  selected: string | null;
  filter?: string;
  hint?: FilingHint | null;
  busy: boolean;
  limited?: boolean;
  choose: (index: number) => void;
}) {
  const current = useRef<HTMLTableRowElement>(null);
  const rows = visibleFilings(links, selected ? '' : filter);
  const suggestion = selected || limited ? undefined : hint?.index;
  useEffect(() => {
    current.current?.scrollIntoView?.({ block: 'nearest' });
  }, [selected, suggestion, source, filter]);
  const sourceHost = new URL(source).hostname;
  const showFiled = links.some(link => !!link.filed);
  const showSize = links.some(link => !!link.size);
  const showHost =
    (!showFiled && !showSize) ||
    links.some(link => new URL(link.url).hostname !== sourceHost);
  const selectedIndex = links.findIndex(link => link.url === selected);
  return (
    <section className="pilot-preview" aria-label="Public register preview">
      <p className="type-mono-meta">
        Extracted links · No browser scripts or cookies
      </p>
      <div className="pilot-register">
        <header>
          <i aria-hidden="true" className="pilot-window-dots" />
          <div className="pilot-address">
            <LockKeyhole aria-hidden="true" />
            <code dir="ltr" title={source}>
              {source}
            </code>
          </div>
          <span>Read-only preview</span>
        </header>
        <div className="pilot-register-body">
          <small className="type-mono-meta">Public filings register</small>
          <h2>
            <bdi>{displayLabel(heading ?? '') || sourceHost}</bdi>
          </h2>
          <p>
            {linkSummary(links)}
            {limited ? ' · Partial list' : ''} ·{' '}
            {selected
              ? 'Review the destination in Pilot.'
              : 'Select a link to review its destination.'}
          </p>
          <table
            aria-label={
              links.some(l => l.kind === 'page')
                ? 'Links on the approved page'
                : 'PDF links on the approved page'
            }
          >
            <thead>
              <tr>
                <th scope="col">Document</th>
                {showHost && (
                  <th className="pilot-host" scope="col">
                    From
                  </th>
                )}
                {showFiled && (
                  <th className="pilot-filed" scope="col">
                    Filed
                  </th>
                )}
                <th className="pilot-format" scope="col">
                  Format
                </th>
                {showSize && (
                  <th className="pilot-size" scope="col">
                    Size
                  </th>
                )}
              </tr>
            </thead>
            <tbody>
              {!rows.length && (
                <tr>
                  <td className="pilot-no-links" colSpan={5}>
                    No matching links on this page.
                  </td>
                </tr>
              )}
              {rows.map(({ link, index }) => {
                const host = new URL(link.url).hostname;
                const active = index === selectedIndex;
                return (
                  <tr
                    key={index}
                    ref={active || index === suggestion ? current : undefined}
                    data-current={active}
                    data-suggested={index === suggestion}
                  >
                    <td>
                      <button
                        type="button"
                        disabled={busy || !!selected}
                        aria-pressed={active}
                        onClick={event => {
                          if (event.isTrusted && document.hasFocus())
                            choose(index);
                        }}
                        title={link.url}
                      >
                        {link.kind === 'page' && <Globe aria-hidden="true" />}
                        <span>
                          <bdi>{filingTitle(link)}</bdi>
                          {link.issuer && (
                            <small>
                              <bdi>{displayLabel(link.issuer)}</bdi>
                            </small>
                          )}
                        </span>
                        {active && (
                          <span className="pilot-pointer" aria-hidden="true">
                            <MousePointer2 />
                            Pilot
                          </span>
                        )}
                      </button>
                    </td>
                    {showHost && (
                      <td
                        title={link.url}
                        data-cross-site={host !== sourceHost}
                      >
                        <bdi dir="ltr">{host}</bdi>
                        {host !== sourceHost && <small>Different host</small>}
                      </td>
                    )}
                    {showFiled && <td>{link.filed ?? '—'}</td>}
                    <td className="pilot-format">
                      {link.kind === 'page' ? 'Page' : 'PDF'}
                    </td>
                    {showSize && (
                      <td className="pilot-size">{link.size ?? '—'}</td>
                    )}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </section>
  );
}
