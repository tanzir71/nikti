import type { EvidenceCard } from '@contracts/index';

export interface EvidenceRow {
  key: string;
  entity: string;
  metric: string;
  unit: string | null;
  cells: Map<string, EvidenceCard>;
}

// Match Rust's primary_value: V9 precedes V10, even though object keys are
// serialized lexically. Later placeholders may contain dates in the label.
export function exactEvidenceValue(card: EvidenceCard): string | undefined {
  return Object.entries(card.values)
    .filter(([key]) => /^V\d+$/.test(key))
    .sort(([left], [right]) => Number(left.slice(1)) - Number(right.slice(1)))[0]?.[1];
}

export function evidenceLabel(metric: string) {
  const parts = metric.split(/\s+\/\s+|\s*\|\|\s*/).map(part => part.trim()).filter(Boolean);
  // A slash in "profit / (loss)" belongs to the measure, not the hierarchy.
  if (parts.length > 1 && parts.at(-1)?.startsWith('(')) {
    const last = parts.pop();
    parts[parts.length - 1] += ` / ${last}`;
  }
  const name = parts.at(-1) ?? metric;
  const context = parts.slice(-3, -1).filter(part => part !== name && part.toLowerCase() !== 'reported').join(' · ');
  return { name, context };
}

export function evidenceRows(cards: EvidenceCard[]) {
  const rows: EvidenceRow[] = [];
  const periods = new Map<string, number>();
  const other: EvidenceCard[] = [];
  for (const card of cards) {
    const key = card.seriesKey;
    if (!key || exactEvidenceValue(card) === undefined) { other.push(card); continue; }
    periods.set(key.period, key.periodOrdinal);
    const identity = JSON.stringify([key.entityId, key.metric, key.unit]);
    // Retain conflicting and repeated observations; never silently pick one.
    let row = rows.find(item => item.key.startsWith(`${identity}:`) && !item.cells.has(key.period));
    if (!row) {
      row = { key: `${identity}:${rows.length}`, entity: key.entityName, metric: key.metric, unit: key.unit, cells: new Map() };
      rows.push(row);
    }
    row.cells.set(key.period, card);
  }
  return { rows, periods: [...periods].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([period]) => period), other };
}

export function evidenceSummary(card: EvidenceCard) {
  return card.summary.replace(/\{([VD]\d+)\}/g, (placeholder, key: string) => card.values[key] ?? placeholder);
}

export function evidenceClipboardText(cards: EvidenceCard[]) {
  const lines = ['Available source records · values as reported', 'Company\tMetric\tPeriod\tValue\tEvidence'];
  for (const card of cards) {
    const key = card.seriesKey;
    const fields = key && exactEvidenceValue(card) !== undefined
      ? [key.entityName, key.metric, key.period, exactEvidenceValue(card)!, card.id]
      : [card.label, evidenceSummary(card), card.id];
    lines.push(fields.map(field => field.replace(/[\t\r\n]+/g, ' ')).join('\t'));
  }
  return lines.join('\n');
}
