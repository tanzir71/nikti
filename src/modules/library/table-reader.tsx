import { useEffect, useRef, useState } from 'react';
import { MessagesSquare } from 'lucide-react';
import { SheetPreview, type RangeImage } from '@/modules/pilot/sheet';
import { IconButton, Tag } from '@/ui';
import { letter } from './column-letter';

type Cell = { value: string; heading: boolean; across: number; down: number };
export type TableEvidence = {
  excel?: { top: number; left: number; preview?: RangeImage };
  partial: boolean;
  tables: Array<{ caption: string; rows: Cell[][] }>;
};

export function TableReader({
  evidence,
  source,
  hash,
  focus,
  review,
}: {
  evidence: TableEvidence;
  source: string;
  hash: string;
  focus?: string;
  review?: (table: number, row: number) => Promise<void>;
}) {
  const [search, find] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const selected = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    if (focus) selected.current?.scrollIntoView?.({ block: 'center' });
  }, [focus, evidence]);
  async function startReview(table: number, row: number) {
    if (!review || saving) return;
    setSaving(true);
    setError('');
    try {
      await review(table, row);
    } catch (error) {
      setError(String(error));
    } finally {
      setSaving(false);
    }
  }
  const origin = evidence.excel;
  const needle = search.trim().toLocaleLowerCase();
  const match = (value: string) =>
    needle.length > 0 && value.toLocaleLowerCase().includes(needle);
  const matches = evidence.tables.reduce(
    (sum, table) =>
      sum +
      table.rows.reduce(
        (n, row) => n + row.filter(c => match(c.value)).length,
        0,
      ),
    0,
  );
  return (
    <div className="pilot-reading">
      <header>
        <Tag outline>{origin ? 'Excel range' : 'Table extract'}</Tag>
        <label>
          Find in tables
          <input
            type="search"
            value={search}
            onChange={event => find(event.target.value)}
          />
        </label>
        {needle && (
          <small role="status">
            {matches} matching {matches === 1 ? 'cell' : 'cells'}
          </small>
        )}
      </header>
      {error && (
        <p className="reader-match" role="alert">
          {error}
        </p>
      )}
      {review && (
        <small>
          Use the thread button beside a row to review it with a citation.
        </small>
      )}
      {origin?.preview && (
        <SheetPreview image={origin.preview} label={source} />
      )}
      {evidence.partial && (
        <p className="reader-match" role="status">
          Partial extract. Some rows or tables could not be included. Review the
          source before using these values.
        </p>
      )}
      {evidence.tables.map((table, number) => (
        <section key={number}>
          <div className="reading-head">
            <h2 dir="auto">{table.caption || 'Table ' + (number + 1)}</h2>
            <small>
              {table.rows.length} {table.rows.length === 1 ? 'row' : 'rows'}
            </small>
          </div>
          <div
            className="reading-scroll"
            role="region"
            tabIndex={0}
            aria-label={table.caption || 'Table ' + (number + 1)}
          >
            <table data-excel={!!origin}>
              {origin && (
                <thead>
                  <tr>
                    {review && (
                      <th className="reading-review" scope="col">
                        Cite
                      </th>
                    )}
                    <th scope="col">Row</th>
                    {table.rows[0]?.map((_, i) => (
                      <th scope="col" key={i}>
                        {letter(origin.left + i)}
                      </th>
                    ))}
                  </tr>
                </thead>
              )}
              <tbody>
                {table.rows.map((row, r) => (
                  <tr
                    key={r}
                    ref={
                      focus === 'pilot-row/' + number + '/' + r
                        ? selected
                        : undefined
                    }
                    data-cited={focus === 'pilot-row/' + number + '/' + r}
                  >
                    {review && (
                      <td className="reading-review">
                        <IconButton
                          label={
                            'Review table ' +
                            (number + 1) +
                            ', row ' +
                            ((origin?.top ?? 0) + r + 1) +
                            ' in a thread'
                          }
                          disabled={
                            saving || row.every(cell => !cell.value.trim())
                          }
                          onClick={() => void startReview(number, r)}
                        >
                          <MessagesSquare />
                        </IconButton>
                      </td>
                    )}
                    {origin && <th scope="row">{origin.top + r + 1}</th>}
                    {row.map((cell, c) => {
                      const Element = cell.heading ? 'th' : 'td';
                      return (
                        <Element
                          key={c}
                          dir="auto"
                          title={
                            origin
                              ? letter(origin.left + c) + (origin.top + r + 1)
                              : undefined
                          }
                          colSpan={cell.across}
                          rowSpan={cell.down}
                          data-match={match(cell.value)}
                        >
                          {cell.value}
                        </Element>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <footer>
            <span dir="ltr">{source}</span>
            <code title={hash}>
              SHA256 {hash.slice(0, 6)}…{hash.slice(-6)}
            </code>
          </footer>
        </section>
      ))}
    </div>
  );
}
