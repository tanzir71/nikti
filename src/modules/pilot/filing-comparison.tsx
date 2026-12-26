import { useEffect, useState } from 'react';
import {
  ArrowUpRight,
  ChevronLeft,
  ChevronRight,
  FileDiff,
} from 'lucide-react';
import { desktop } from '@/lib/ipc';
import { Button, IconButton } from '@/ui';

interface Filing {
  id: string;
  title: string;
  hash: string;
  pages: number;
  company: string | null;
  period: string | null;
}

interface Choices {
  current: Filing;
  choices: Filing[];
  more: boolean;
  selected?: string | null;
}

export interface Comparison {
  earlier: Filing;
  current: Filing;
  changes: Array<{ page: number; before: string; after: string }>;
  unread: number[];
  summary: string;
}

type Open = (id: string, page?: number) => void;

function label(file: Filing) {
  return [file.title, file.company, file.period, file.hash.slice(0, 8)]
    .filter(Boolean)
    .join(' · ');
}

export function EarlierFiling({
  id,
  busy,
  compare,
  done,
  open,
}: {
  id: string;
  busy: boolean;
  compare: (params: Record<string, string>) => void;
  done?: Comparison;
  open: Open;
}) {
  const [search, type] = useState('');
  const [offset, move] = useState(0);
  const [selection, select] = useState('');
  const [page, show] = useState<Choices>();
  const [error, fail] = useState('');
  const [revision, reload] = useState(0);
  useEffect(() => {
    if (done) return;
    let active = true;
    const timer = window.setTimeout(() => {
      void desktop<Choices>('pilot_prior_filings', { id, search, offset })
        .then(result => {
          if (active) {
            show(result);
            select(result.selected ?? '');
          }
        })
        .catch(reason => {
          if (active) fail(String(reason));
        });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [id, search, offset, revision, done]);

  function changePage(offset: number) {
    fail('');
    select('');
    show(undefined);
    move(offset);
    reload(current => current + 1);
  }
  if (done) return <FilingChanges result={done} open={open} />;
  const earlier = page?.choices.find(item => item.id === selection);
  return (
    <section className="pilot-prior" aria-label="Earlier filing">
      <h2>
        <FileDiff /> Compare filings
      </h2>
      <p>
        Choose the earlier PDF for the same company and reporting period. Only
        files already in the Library are searched.
      </p>
      {page && (
        <small>
          New filing · <bdi>{label(page.current)}</bdi>
        </small>
      )}
      <input
        type="search"
        placeholder="Find an earlier PDF"
        aria-label="Find an earlier PDF"
        maxLength={120}
        value={search}
        disabled={busy}
        onChange={e => {
          type(e.currentTarget.value);
          changePage(0);
        }}
      />
      {error ? (
        <p role="alert">{error}</p>
      ) : !page ? (
        <small>Looking in the Library…</small>
      ) : page.choices.length ? (
        <select
          value={selection}
          aria-label="Earlier PDF"
          disabled={busy}
          onChange={e => select(e.currentTarget.value)}
        >
          <option value="">Choose a PDF…</option>
          {page.choices.map(item => (
            <option key={item.id} value={item.id}>
              {label(item)}
            </option>
          ))}
        </select>
      ) : (
        <p role="status">
          {search
            ? 'No saved PDF matches this search.'
            : 'Not in what we have. Import the earlier filing in the Library or make a separate request for it.'}
        </p>
      )}
      {earlier && <small dir="auto">{label(earlier)}</small>}
      <div className="pilot-diff-controls">
        {offset > 0 && (
          <IconButton
            label="Previous PDFs"
            disabled={busy}
            onClick={() => changePage(Math.max(0, offset - 12))}
          >
            <ChevronLeft />
          </IconButton>
        )}
        {page?.more && (
          <IconButton
            label="More PDFs"
            disabled={busy}
            onClick={() => changePage(offset + 12)}
          >
            <ChevronRight />
          </IconButton>
        )}
        <Button variant="ghost" disabled={busy} onClick={() => changePage(0)}>
          Refresh
        </Button>
        <Button
          disabled={busy || !earlier}
          onClick={() => {
            if (earlier && page)
              compare({
                id,
                earlierId: earlier.id,
                earlierHash: earlier.hash,
                currentHash: page.current.hash,
              });
          }}
        >
          Compare text
        </Button>
      </div>
    </section>
  );
}

export function FilingChanges({
  result,
  open,
}: {
  result: Comparison;
  open: Open;
}) {
  const [index, select] = useState(0);
  const change = result.changes[index];
  const partial = result.unread.length > 0;
  return (
    <section className="pilot-diff" aria-label="Filing comparison">
      <header>
        <h2>
          <FileDiff /> Filing comparison
        </h2>
        <small>Indexed text · On this device</small>
      </header>
      <p>
        Matching page numbers, with unchanged sentences omitted. Moved text may
        appear as a change.
      </p>
      {partial && (
        <details className="pilot-unread">
          <summary>
            Not in what we have · {result.unread.length}{' '}
            {result.unread.length === 1 ? 'page' : 'pages'} skipped
          </summary>
          <p>
            One or both PDFs lack readable text on these pages. Check the
            originals or run OCR in the Library.
          </p>
          <p>{result.unread.join(', ')}</p>
        </details>
      )}
      {change ? (
        <div className="pilot-diff-controls">
          <IconButton
            label="Previous change"
            disabled={index === 0}
            onClick={() => select(index - 1)}
          >
            <ChevronLeft />
          </IconButton>
          <select
            aria-label="Changed page"
            value={index}
            onChange={e => select(Number(e.currentTarget.value))}
          >
            {result.changes.map((item, i) => (
              <option key={item.page} value={i}>
                Page {item.page}
              </option>
            ))}
          </select>
          <IconButton
            label="Next change"
            disabled={index + 1 >= result.changes.length}
            onClick={() => select(index + 1)}
          >
            <ChevronRight />
          </IconButton>
          <small aria-live="polite">
            {index + 1} of {result.changes.length} changed pages
          </small>
        </div>
      ) : (
        <strong>
          {result.unread.length ===
          Math.max(result.earlier.pages, result.current.pages)
            ? 'No pages could be compared.'
            : 'No wording changes found on the pages compared.'}
        </strong>
      )}
      <div className="pilot-diff-pages" key={change?.page}>
        {([result.earlier, result.current] as const).map((file, i) => {
          const target = change?.page ?? result.unread[0];
          const hasPage = target !== undefined && target <= file.pages;
          const text = i === 0 ? change?.before : change?.after;
          return (
            <article key={file.id}>
              <small>{i ? 'New filing' : 'Earlier filing'}</small>
              <strong dir="auto">{file.title}</strong>
              <small>
                {[
                  file.company,
                  file.period,
                  'SHA-256 ' + file.hash.slice(0, 12),
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </small>
              <Button
                variant="ghost"
                onClick={() => open(file.id, hasPage ? target : undefined)}
              >
                {hasPage ? 'Open page ' + target : 'Open PDF'} <ArrowUpRight />
              </Button>
              {change &&
                (text ? (
                  <blockquote dir="auto">{text}</blockquote>
                ) : (
                  <p>
                    {hasPage
                      ? 'No wording unique to this page.'
                      : 'This PDF ends before this page.'}
                  </p>
                ))}
            </article>
          );
        })}
      </div>
    </section>
  );
}
