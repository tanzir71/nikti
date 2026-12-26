import type { Figure } from '@/modules/claims/explain';

const order = new Intl.Collator('en', { numeric: true });

// Preserve source labels. Quarters can arrive in either order ("Q3 FY26",
// "2026-Q3"). Sorting the text alone puts Q4 of every year last.
function periodKey(period: string) {
  const text = period
    .trim()
    .toUpperCase()
    .replace(/[\s_/-]+/gu, '');
  const first = /^Q([1-4])(?:FY)?(\d{4}|\d{2})$/.exec(text);
  const last = /^(?:FY)?(\d{4}|\d{2})Q([1-4])$/.exec(text);
  const year = first?.[2] || last?.[1];
  const quarter = first?.[1] || last?.[2];
  if (year && quarter)
    return {
      kind: 'quarter',
      year: Number(year) + (year.length === 2 ? 2000 : 0),
      part: Number(quarter),
    };
  const annual = /^(?:FY)?(\d{4})$/.exec(text) || /^FY(\d{2})$/.exec(text);
  if (annual)
    return {
      kind: 'year',
      year: Number(annual[1]) + (annual[1].length === 2 ? 2000 : 0),
      part: 4,
    };
  const date = /^(\d{4})[-/](\d{2})[-/](\d{2})$/.exec(period);
  if (date)
    return {
      kind: 'date',
      year: Number(date[1]),
      part: Math.ceil(Number(date[2]) / 3),
    };
  return { kind: 'other', year: 0, part: 0 };
}

export function comparePeriods(a: string, b: string) {
  const x = periodKey(a),
    y = periodKey(b);
  return x.year - y.year || x.part - y.part || order.compare(a, b);
}
export function dimension(f: Figure) {
  return JSON.stringify([f.model, f.basis, f.unit, f.scale, f.currency]);
}
export function numeric(f: Figure) {
  return f.value.trim() !== '' && Number.isFinite(Number(f.value));
}

export function seriesFor(facts: Figure[], item: Figure) {
  const kind = periodKey(item.period).kind;
  const key = dimension(item);
  const matches = facts.filter(
    f =>
      f.company === item.company &&
      dimension(f) === key &&
      numeric(f) &&
      periodKey(f.period).kind === kind &&
      comparePeriods(f.period, item.period) <= 0,
  );
  const periods = new Map<string, Figure | null>();
  for (const row of matches) {
    // Multiple unresolved observations aren't a single plot point. Keep
    // every original value available to review on the Statements tab.
    periods.set(row.period, periods.has(row.period) ? null : row);
  }
  return [...periods.values()]
    .filter((f): f is Figure => !!f)
    .sort((a, b) => comparePeriods(a.period, b.period))
    .slice(-12)
    .map(f => ({ ...f, y: Number(f.value) }));
}

export function periodCount(count: number, period: string) {
  const { kind } = periodKey(period);
  const label =
    kind === 'year' ? 'year' : kind === 'quarter' ? 'quarter' : 'period';
  return count + ' ' + label + (count === 1 ? '' : 's');
}

// Only compare a second metric when its basis, units, scale and currency
// also match across companies. No extrapolation for missing peers.
export function peerContext(all: Figure[], selected: Figure, peers: Figure[]) {
  if (!peers.length) return;
  const companies = new Set([selected.company, ...peers.map(f => f.company)]);
  const options = new Map<string, Map<string, Figure | null>>();
  for (const f of all) {
    if (
      !companies.has(f.company) ||
      f.period !== selected.period ||
      f.currency !== selected.currency ||
      f.basis !== selected.basis ||
      !numeric(f) ||
      f.model === selected.model
    )
      continue;
    const key = dimension(f);
    const rows = options.get(key) ?? new Map<string, Figure | null>();
    rows.set(f.company, rows.has(f.company) ? null : f);
    options.set(key, rows);
  }
  const candidates = [...options.values()].filter(
    rows => rows.get(selected.company) && peers.some(p => rows.get(p.company)),
  );
  const priority = (rows: Map<string, Figure | null>) => {
    const own = rows.get(selected.company);
    if (
      own &&
      /(?:useful|tractor|asset)[ _-]?life/i.test(own.label + ' ' + own.model)
    )
      return 0;
    if (own && /net_debt_to_ebitda|gross_margin/.test(own.model)) return 1;
    return 2;
  };
  return candidates.sort(
    (a, b) => priority(a) - priority(b) || b.size - a.size,
  )[0];
}
