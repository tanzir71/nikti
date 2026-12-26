import { letter } from './column-letter';
import { useEffect, useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { desktop } from '@/lib/ipc';
import { Button, IconButton } from '@/ui';

interface SheetRange {
  sheets: string[];
  rows: string[][];
  top: number;
  left: number;
  width: number;
  height: number;
  clipped: boolean;
}
export function SheetReader({ id }: { id: string }) {
  const [position, move] = useState({ sheet: 0, row: 0, column: 0 });
  const [view, show] = useState<SheetRange>();
  const [error, setError] = useState('');
  const { row, column, sheet } = position;
  useEffect(() => {
    let active = true;
    show(undefined);
    setError('');
    void desktop<SheetRange>('shelf_sheet', { id, ...position })
      .then(data => {
        if (active) show(data);
      })
      .catch(e => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [id, position]);
  if (error) return <p role="alert">{error}</p>;
  if (!view) return <p role="status">Opening workbook…</p>;
  const labels =
    view.rows[0]?.map((_, i) => letter(view.left + column + i)) ?? [];
  return (
    <div className="sheet-reader">
      <header>
        <select
          value={sheet}
          aria-label="Worksheet"
          onChange={event =>
            move({ sheet: Number(event.target.value), column: 0, row: 0 })
          }
        >
          {view.sheets.map((name, i) => (
            <option value={i} key={name}>
              {name}
            </option>
          ))}
        </select>
        <IconButton
          label="Previous columns"
          disabled={!column}
          onClick={() =>
            move({ ...position, column: Math.max(0, column - 16) })
          }
        >
          <ChevronLeft />
        </IconButton>
        <code>{labels.length ? labels[0] + ' – ' + labels.at(-1) : '—'}</code>
        <IconButton
          label="Next columns"
          disabled={column + labels.length >= view.width}
          onClick={() => move({ ...position, column: column + 16 })}
        >
          <ChevronRight />
        </IconButton>
        <Button
          disabled={!row}
          onClick={() => move({ ...position, row: Math.max(0, row - 80) })}
        >
          Previous rows
        </Button>
        <Button
          disabled={row + view.rows.length >= view.height}
          onClick={() => move({ ...position, row: row + 80 })}
        >
          Next rows
        </Button>
      </header>
      {view.clipped && <p>Long cells are shortened in this preview.</p>}
      {view.height ? (
        <div className="sheet-range" key={sheet + '-' + row + '-' + column}>
          <table aria-label={view.sheets[sheet]}>
            <thead>
              <tr>
                <th />
                {labels.map(name => (
                  <th key={name} scope="col">
                    {name}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {view.rows.map((cells, i) => {
                const number = view.top + row + i + 1;
                return (
                  <tr key={number}>
                    <th scope="row">{number}</th>
                    {cells.map((text, j) => (
                      <td dir="auto" title={labels[j] + number} key={j}>
                        {text}
                      </td>
                    ))}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      ) : (
        <p>This worksheet is empty.</p>
      )}
    </div>
  );
}
