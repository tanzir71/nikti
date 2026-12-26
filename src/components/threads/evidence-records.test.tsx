import type { EvidenceCard } from '@contracts/index';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { evidenceClipboardText, evidenceLabel, exactEvidenceValue } from './evidence-data';
import { EvidenceRecords } from './evidence-records';

export function sourceCard(id: string, period: string, value: string): EvidenceCard {
  return {
    id, kind: 'fact', sourceKind: 'local_document', citation: null,
    label: `Company · Reported / Investments || Associate A / Profit for the year · ${period}`,
    summary: 'Reported {V9} as of {V10}', values: { V10: '2025', V9: value },
    seriesKey: { entityId: 'company', entityName: 'Company', metric: 'Reported / Investments || Associate A / Profit for the year', period, periodOrdinal: period.startsWith('2025') ? 2 : 1, unit: 'SAR' },
    confidence: .99, asOf: '2026-10-01T00:00:00Z', usedBy: [],
  };
}

describe('Source record presentation', () => {
  it('pivots periods, keeps exact precision and negative values, and links every observation', () => {
    const onEvidence = vi.fn();
    render(<EvidenceRecords cards={[sourceCard('E1', '2024-12-31 (yearly)', '(4,183,000.0000) SAR'), sourceCard('E2', '2025-12-31 (yearly)', '9007199254740993.123456789 SAR')]} onEvidence={onEvidence} />);
    const table = screen.getByRole('table');
    expect(within(table).getAllByRole('row')).toHaveLength(2);
    expect(within(table).getAllByRole('columnheader').map(cell => cell.textContent)).toEqual(['Metric', '2025-12-31 (yearly)', '2024-12-31 (yearly)']);
    expect(within(table).getByText('Profit for the year')).toBeInTheDocument();
    expect(within(table).getByText('Investments · Associate A')).toBeInTheDocument();
    expect(within(table).getByText('(4,183,000.0000) SAR')).toBeInTheDocument();
    expect(within(table).getByText('9007199254740993.123456789 SAR')).toBeInTheDocument();
    fireEvent.click(within(table).getByRole('button', { name: 'Open evidence E2' }));
    expect(onEvidence).toHaveBeenCalledWith('E2');
    expect(screen.getByText('Source details · 2 records').closest('details')).not.toHaveAttribute('open');
  });

  it('retains conflicting observations and separates unknown units from known units', () => {
    const first = sourceCard('E1', '2025-12-31 (yearly)', '1.00 SAR');
    const conflict = sourceCard('E2', '2025-12-31 (yearly)', '2.00 SAR');
    const unknown = sourceCard('E3', '2024-12-31 (yearly)', '3.00');
    unknown.seriesKey!.unit = null;
    render(<EvidenceRecords cards={[first, conflict, unknown]} />);
    const table = screen.getByRole('table');
    expect(within(table).getAllByRole('row')).toHaveLength(4);
    for (const value of ['1.00 SAR', '2.00 SAR', '3.00']) expect(within(table).getByText(value)).toBeInTheDocument();
    expect(within(table).getByText('Unit: Not specified')).toBeInTheDocument();
    expect(screen.queryByText('Values as reported · SAR')).not.toBeInTheDocument();
    expect(within(table).getAllByText('Not returned')).toHaveLength(3);
  });

  it('restores full non-series excerpts without manufacturing numeric columns', () => {
    const card = sourceCard('E1', 'FY2025', '0.00 SAR');
    card.seriesKey = null;
    render(<EvidenceRecords cards={[card]} />);
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.getByText('Reported 0.00 SAR as of 2025')).toBeInTheDocument();
  });

  it('copies exact values rather than date placeholders and retains source identities', () => {
    const card = sourceCard('E3', 'FY2025', '0.0000 SAR');
    expect(exactEvidenceValue(card)).toBe('0.0000 SAR');
    expect(evidenceClipboardText([card])).toContain('FY2025\t0.0000 SAR\tE3');
    expect(evidenceClipboardText([card])).toContain(card.seriesKey!.metric);
    expect(evidenceLabel('Reported / Interest || Subsidiary / Net profit / (loss) for the year')).toEqual({ name: 'Net profit / (loss) for the year', context: 'Interest · Subsidiary' });
  });
});
