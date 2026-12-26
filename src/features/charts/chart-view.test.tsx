import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { ChartView } from './chart-view';
import type { ChartSpecV1 } from '@contracts/index';

describe('cited charts', () => {
  it('renders exact source strings beyond JavaScript number precision', () => {
    const spec: ChartSpecV1 = {
      draft: { version: 1, title: 'Exact revenue', kind: { type: 'kpi', valueKey: 'value' }, columns: ['value'], data: [{ value: '9,007,199,254,740,993.001' }], rowCitations: [[]], series: [{ key: 'value', label: 'Revenue', provenance: 'analyst', stackId: null }] },
      plot: { rows: [{ value: 10000 }], ticks: [], domain: [0, 10000] },
    };
    render(<ChartView spec={spec} />);
    expect(screen.getByText('9,007,199,254,740,993.001')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Export HTML' })).not.toBeInTheDocument();
  });
});
