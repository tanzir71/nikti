import type { ChartSpec } from '@contracts/index';
import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { ChartAnnotationList, ChartDataTable } from './chart';

const spec: ChartSpec = {
  id: 'chart-1',
  supersedes: null,
  kind: 'line',
  title: 'ACME · revenue',
  subtitle: null,
  x: { id: 'period', label: 'Period', unit: null },
  y: [{ id: 'value', label: 'Revenue', unit: 'SAR' }],
  series: [
    {
      id: 'revenue',
      label: 'Revenue',
      kindOverride: null,
      axis: 0,
      points: [
        { x: 'FY2023', xOrdinal: 1, y: '4,183,000 SAR', cardId: 'E1' },
        { x: 'FY2024', xOrdinal: 2, y: null, cardId: null },
      ],
    },
  ],
  annotations: [],
  palette: { name: 'default_workspace' },
  numberFormat: { unit: 'SAR', decimals: null, preserveExact: true },
  sourceNote: '1 source · as of 11 Mar 2026',
  cardIds: ['E1'],
};

describe('ChartDataTable', () => {
  it('keeps exact visible-series values and genuine gaps', () => {
    const { getByText } = render(<ChartDataTable spec={spec} />);
    expect(getByText('4,183,000 SAR')).toBeInTheDocument();
    expect(getByText('Missing')).toBeInTheDocument();
  });
});

describe('ChartAnnotationList', () => {
  it('keeps deterministic target and event labels visible outside the canvas', () => {
    const annotated: ChartSpec = {
      ...spec,
      annotations: [{ label: 'Covenant threshold', x: null, y: '4,000,000 SAR' }],
    };
    const { getByText } = render(<ChartAnnotationList spec={annotated} />);
    expect(getByText('Covenant threshold')).toBeInTheDocument();
    expect(getByText('4,000,000 SAR')).toBeInTheDocument();
  });
});
