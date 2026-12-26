import { useEffect, useRef, useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { desktop as invoke } from '@/lib/ipc';
import { IconButton, SearchInput, Tag } from '@/ui';

type SavedRecord = {
  id: string;
  record: string;
  label: string;
  company: string;
  period: string;
  value: string;
  scale: number | null;
  unit: string | null;
  basis: string;
  form: string | null;
  filed: string | null;
  accession: string | null;
  active: boolean;
  cited: boolean;
};
type Records = { items: SavedRecord[]; more: boolean };

export function RecordReader({ id, focus }: { id: string; focus?: string }) {
  const [data, setData] = useState<Records>();
  const [search, setSearch] = useState('');
  const [offset, setOffset] = useState(0);
  const [error, setError] = useState('');
  const bar = useRef<HTMLElement>(null);
  useEffect(() => {
    let active = true;
    setError('');
    setData(undefined);
    const timer = window.setTimeout(
      () => {
        void invoke<Records>('shelf_records', {
          id,
          focus: focus ?? null,
          search,
          offset,
        })
          .then(records => {
            if (!active) return;
            setData(records);
            bar.current?.parentElement?.scrollTo({ top: 0 });
          })
          .catch(e => {
            if (active) setError(String(e));
          });
      },
      search ? 180 : 0,
    );
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [id, focus, search, offset]);

  return (
    <>
      <header className="snapshot-bar" ref={bar}>
        <SearchInput
          aria-label="Search saved records"
          placeholder="Find a figure, period or filing"
          maxLength={120}
          value={search}
          onChange={e => {
            setSearch(e.target.value);
            setOffset(0);
          }}
        />
        <IconButton
          label="Previous records"
          disabled={offset === 0}
          onClick={() => setOffset(o => Math.max(0, o - 40))}
        >
          <ChevronLeft />
        </IconButton>
        {data?.items.length ? (
          <span>
            {offset + 1}–{offset + data.items.length}
          </span>
        ) : null}
        <IconButton
          label="Next records"
          disabled={!data?.more}
          onClick={() => setOffset(o => o + 40)}
        >
          <ChevronRight />
        </IconButton>
      </header>
      {error ? (
        <p role="alert">{error}</p>
      ) : !data ? (
        <p role="status">Opening saved records…</p>
      ) : (
        <>
          {focus &&
            !offset &&
            !search &&
            !data.items.some(item => item.cited) && (
              <p className="table-note" role="status">
                The cited record is unavailable in this snapshot. Other saved
                records are shown below.
              </p>
            )}
          {!data.items.length && (
            <p className="table-note">
              {search
                ? 'No records match this search.'
                : 'No records are available for this snapshot.'}
            </p>
          )}
          <div className="snapshot-rows">
            {data.items.map(item => (
              <details key={item.id} open={item.cited} data-cited={item.cited}>
                <summary>
                  <span>
                    <strong dir="auto">{item.label}</strong>
                    {item.cited && <Tag>Cited</Tag>}
                    {!item.active && <Tag>Superseded</Tag>}
                    <small>
                      {[item.company, item.form, item.period]
                        .filter(Boolean)
                        .join(' · ')}
                    </small>
                  </span>
                  <code>
                    {item.value}
                    {item.scale ? ' × 10^' + item.scale : ''} {item.unit}
                  </code>
                </summary>
                <dl>
                  <dt>Basis</dt>
                  <dd>{item.basis}</dd>
                  {item.filed && (
                    <>
                      <dt>Filed</dt>
                      <dd>{item.filed}</dd>
                    </>
                  )}
                  {item.accession && (
                    <>
                      <dt>Accession</dt>
                      <dd>{item.accession}</dd>
                    </>
                  )}
                  <dt>Record</dt>
                  <dd>{item.record}</dd>
                </dl>
              </details>
            ))}
          </div>
        </>
      )}
    </>
  );
}
