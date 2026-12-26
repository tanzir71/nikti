export interface PastedGrid {
  raw: string;
  cells: string[][];
  source: 'html' | 'tsv' | 'csv';
  rows: number;
  columns: number;
}

export interface ClipboardDataLike {
  getData(type: string): string;
}

export function parsePastedGrid(clipboard: ClipboardDataLike): PastedGrid | null {
  const html = clipboard.getData('text/html');
  if (html) {
    const document = new DOMParser().parseFromString(html, 'text/html');
    const table = document.querySelector('table');
    if (table) {
      const cells = Array.from(table.rows).map((row) =>
        Array.from(row.cells).map((cell) => clean(cell.textContent ?? '')),
      );
      const rectangular = normalize(cells);
      if (rectangular) {
        return {
          raw: clipboard.getData('text/plain') || rectangular.map((row) => row.join('\t')).join('\n'),
          cells: rectangular,
          source: 'html',
          rows: rectangular.length,
          columns: rectangular[0].length,
        };
      }
    }
  }

  const raw = clipboard.getData('text/plain').replace(/\r\n?/gu, '\n').trim();
  if (raw.split('\n').length < 2) return null;
  const source = raw.includes('\t') ? 'tsv' : 'csv';
  const cells = source === 'tsv'
    ? raw.split('\n').map((line) => line.split('\t').map(clean))
    : parseCsv(raw);
  const rectangular = normalize(cells);
  if (!rectangular) return null;
  return {
    raw,
    cells: rectangular,
    source,
    rows: rectangular.length,
    columns: rectangular[0].length,
  };
}

export function looksLikeFinancialSentence(value: string) {
  return /\d/u.test(value)
    && /\b(revenue|sales|profit|income|cash|debt|borrowings|receivables|assets|liabilities|equity|ebitda|margin)\b/iu.test(value);
}

function clean(value: string) {
  return value.replace(/\u00a0/gu, ' ').replace(/\s+/gu, ' ').trim();
}

function normalize(cells: string[][]) {
  if (cells.length < 2 || cells.length > 200) return null;
  const columns = Math.max(...cells.map((row) => row.length));
  if (columns < 2 || columns > 30) return null;
  if (cells.some((row) => row.length !== columns || row.some((cell) => cell.length > 500))) return null;
  return cells;
}

function parseCsv(raw: string) {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let quoted = false;
  for (let index = 0; index < raw.length; index += 1) {
    const character = raw[index];
    if (character === '"') {
      if (quoted && raw[index + 1] === '"') {
        cell += '"';
        index += 1;
      } else {
        quoted = !quoted;
      }
    } else if (character === ',' && !quoted) {
      row.push(clean(cell));
      cell = '';
    } else if (character === '\n' && !quoted) {
      row.push(clean(cell));
      rows.push(row);
      row = [];
      cell = '';
    } else {
      cell += character;
    }
  }
  row.push(clean(cell));
  rows.push(row);
  return rows;
}
