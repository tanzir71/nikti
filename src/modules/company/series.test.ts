import { describe, expect, it } from 'vitest';
import { comparePeriods, seriesFor, peerContext } from './series';
import type { Figure } from '@/modules/claims/explain';

const figure = (period: string, company = 'HFS', model = 'margin'): Figure => ({
  id: company + period + model,
  company,
  name: company,
  model,
  label: model,
  period,
  value: '33.5',
  unit: '%',
  scale: 0,
  source: 'Q3',
  document: 'filing',
  page: 27,
  restated: false,
  basis: 'reported',
  currency: 'USD',
  inputs: [],
});
describe('Company time series', () => {
  it('keeps fiscal quarters in chronological order across year boundaries', () => {
    expect(['Q1 FY26', 'Q4 FY25', '2025-Q3'].sort(comparePeriods)).toEqual([
      '2025-Q3',
      'Q4 FY25',
      'Q1 FY26',
    ]);
  });
  it('excludes annual rows, ambiguous values and different currencies from a quarterly series', () => {
    const current = figure('Q2 FY26');
    const values = [
      current,
      figure('FY2025'),
      figure('Q1 FY26'),
      figure('Q1 FY26'),
      { ...figure('Q3 FY25'), currency: 'EUR' },
      figure('Q4 FY25'),
    ];
    expect(seriesFor(values, current).map(f => f.period)).toEqual([
      'Q4 FY25',
      'Q2 FY26',
    ]);
  });
  it('does not manufacture comparable peer context', () => {
    const mine = figure('Q2 FY26');
    const peer = figure(mine.period, 'peer');
    const a = figure(mine.period, mine.company, 'tractor_life');
    const b = figure(mine.period, peer.company, 'tractor_life');
    expect(
      peerContext([mine, peer, a, { ...b, basis: 'restated' }], mine, [peer]),
    ).toBeUndefined();
    expect(
      peerContext([mine, peer, a, b], mine, [peer])?.get(peer.company),
    ).toBe(b);
  });
});
