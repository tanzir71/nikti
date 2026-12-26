import { describe, expect, it, vi } from 'vitest';
import { refreshSource, sourceQuery } from './source-refresh';
import { refreshPacks, syncCatalogues, syncPublicSource } from '@/lib/ipc';

vi.mock('@/lib/ipc', () => ({
  refreshPacks: vi.fn(),
  syncCatalogues: vi.fn(),
  syncPublicSource: vi.fn(),
}));

const fields = (data: Record<string, string> = {}) => {
  const form = new FormData();
  for (const [key, value] of Object.entries(data)) form.set(key, value);
  return form;
};
describe('Settings source requests', () => {
  it('does not pass an arbitrary company name to a list or a latest-rate request', () => {
    for (const id of ['ecb_fx', 'ofac', 'un_sanctions']) {
      expect(
        sourceQuery(
          id,
          fields({ entity: 'Internal label', start: '2026-05-01' }),
        ),
      ).toEqual({ entity: null, offline: false, forceRefresh: true });
    }
  });
  it('preserves explicit public identifiers and date windows', () => {
    const dates = { start: '2026-02-01', end: '2026-02-28' };
    expect(
      sourceQuery(
        'wikimedia_pageviews',
        fields({ ...dates, entity: 'Example article', language: 'en' }),
      ),
    ).toMatchObject({
      entity: 'en:Example article',
      startDate: dates.start,
      endDate: dates.end,
    });
    expect(
      sourceQuery(
        'ecb_fx',
        fields({ ...dates, entity: 'usd,gbp', history: 'on' }),
      ),
    ).toMatchObject({
      entity: 'USD,GBP',
      startDate: dates.start,
      endDate: dates.end,
    });
    expect(
      sourceQuery(
        'worldbank',
        fields({
          entity: 'usa',
          metric: 'inflation_cpi',
          start: '2021',
          end: '2024',
        }),
      ),
    ).toMatchObject({
      entity: 'USA:inflation_cpi',
      startDate: '2021',
      endDate: '2024',
    });
    expect(sourceQuery('sec_edgar', fields({ entity: ' cik42 ' })).entity).toBe(
      'CIK42',
    );
  });
  it('requires a value and a complete ordered range when appropriate', () => {
    expect(() => sourceQuery('gleif', fields())).toThrow();
    expect(() =>
      sourceQuery(
        'wikimedia_pageviews',
        fields({ entity: 'Title', language: 'en' }),
      ),
    ).toThrow();
    expect(() =>
      sourceQuery(
        'imf',
        fields({
          entity: 'GBR',
          metric: 'gdp_current_usd',
          start: '2025',
          end: '2023',
        }),
      ),
    ).toThrow();
    expect(() => sourceQuery('unregistered', fields())).toThrow();
  });
  it('requests one chosen collection and surfaces partial updates', async () => {
    vi.mocked(refreshPacks).mockResolvedValueOnce({
      completedAt: 1,
      outcomes: [
        {
          sourceId: 'saudi_registers',
          status: 'stale',
          filesOrQueries: 1,
          observationsAdded: 0,
          revisions: 0,
          failures: ['File unavailable'],
        },
      ],
    });
    await expect(
      refreshSource('saudi_registers', fields(), 'request'),
    ).rejects.toThrow('File unavailable');
    expect(refreshPacks).toHaveBeenCalledWith('saudi_registers', 'request');
  });
  it('keeps statistical listings and the open data catalogue separate', async () => {
    for (const [id, target] of [
      ['sama_stat', 'sama_stat'],
      ['cma_open_data', 'cma_odl'],
    ]) {
      vi.mocked(syncCatalogues).mockResolvedValueOnce([
        { sourceId: target, status: 'ready', message: null, records: 3 },
      ]);
      await expect(refreshSource(id, fields(), 'request')).resolves.toContain(
        '3 datasets',
      );
      expect(syncCatalogues).toHaveBeenLastCalledWith(target, 'request');
    }
  });
  it('does not turn a failed check into a zero-claim success', async () => {
    vi.mocked(syncPublicSource).mockResolvedValueOnce({
      sourceId: 'gleif',
      claimCount: 0,
      cacheHit: false,
      check: { verdict: 'not_checked', notCheckedReason: 'Several matches' },
    } as Awaited<ReturnType<typeof syncPublicSource>>);
    await expect(
      refreshSource('gleif', fields({ entity: 'Example' }), 'request'),
    ).rejects.toThrow('Several matches');
  });
});
