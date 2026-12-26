// Fictional sweep for Watchlist frame 04. No portfolio, folder or source calls.
import { Watchlist, type Overview } from '@/modules/watchlist/watchlist';
import type { Finding } from '@contracts/index';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

const holdings: [string, string, string, string, number, number, number][] = [
  ['HFS', 'Halden Freight Systems', '8.4', '10-Q', 23, 11, 2],
  ['CRVN', 'Corvane Semiconductor', '7.9', '8-K', 22, 12, 0],
  ['MRDA', 'Meridia Health', '7.1', '10-K', 18, 10, 3],
  ['KSTL', 'Kestrel Payments', '6.6', '10-Q', 9, 12, 2],
  ['BWU', 'Brightwater Utilities', '6.2', '10-K', 2, 13, 0],
  ['TSLE', 'Tessel Energy', '5.8', '10-Q', 28, 14, 0],
  ['ORBX', 'Orbex Industrial', '5.5', '10-Q', 26, 14, 0],
  ['LNDR', 'Lindra Retail Group', '5.1', '', 0, 8, 0],
  ['VSTA', 'Vesta Insurance', '4.7', '10-Q', 20, 13, 1],
];

const flags: [string, Finding['severity'], string, string, string][] = [
  [
    'CRVN',
    'high',
    'register_and_licence_check',
    'Auditor changed two weeks before year end',
    'The dismissal notice predates the reporting date. Review the filing and the successor appointment.',
  ],
  [
    'MRDA',
    'high',
    'restatement_review',
    'Equity restated with no charge to profit',
    'The restatement changes opening equity. Trace the change to the statement of changes in equity.',
  ],
  [
    'HFS',
    'medium',
    'earnings_quality',
    'Depreciation change explains most of the margin gain',
    'Compare the depreciation estimate change with the increase in gross profit.',
  ],
  [
    'KSTL',
    'medium',
    'claim_against_source',
    'Reported leverage differs from the filed figures',
    'The leverage definition differs between the call and the filing.',
  ],
  [
    'BWU',
    'medium',
    'counterparty_concentration',
    'One customer is 12.4% of revenue',
    'The customer share exceeds the concentration threshold for this example.',
  ],
  [
    'KSTL',
    'low',
    'sanctions_screen',
    'Subsidiary name matches a sanctions entry',
    'This is a name match only. Check the registration and country before deciding.',
  ],
  [
    'HFS',
    'low',
    'receivables_against_revenue',
    'Receivables grew faster than revenue',
    'Compare closing receivables with sales for the same periods.',
  ],
];
const checks = [
  'filing',
  'revenue',
  'unit',
  'leverage',
  'margin',
  'related_parties',
  'audit',
  'inventory',
  'backlog',
  'pricing',
  'regulatory',
  'concentration',
  'customers',
  'disclosure',
];
function overview(): Overview {
  const findings = flags.map(
    ([id, severity, detector, headline, rule], i): Finding => {
      const citation = {
        documentId: id + ' · Fictional filing',
        backendRecordId: 'example-' + i,
        page: i + 1,
        bbox: { x1: 24, y1: 56, x2: 250, y2: 90 },
        recordAsOf: '2026-12-23T00:00:00.000Z',
      };
      return {
        id: 'flag-' + i,
        fingerprint: 'sample-' + i,
        detector,
        severity,
        headline,
        rule,
        entities: [id],
        verdict: 'unsupported',
        lifecycle: i < 3 ? 'new' : 'unchanged',
        interpretation: null,
        metrics: {},
        why_benign: [],
        weakest_link_confidence: 0.9,
        evidence: {
          first: {
            id: String(i),
            citation,
            cells: {
              Observation: { value: headline, provenance: 'sourced', citation },
            },
          },
          columns: ['Observation'],
          rest: [],
          as_of: citation.recordAsOf,
          methodology: rule,
        },
      };
    },
  );
  return {
    companies: holdings.map(
      ([ticker, name, weight, form, day, passed, warnings]) => ({
        id: ticker,
        ticker,
        name,
        weight,
        form,
        filing: Date.UTC(2026, day > 23 ? 10 : 11, day || 1) / 1000,
        records: day ? 100 : 0,
        checks: Object.fromEntries(
          checks.map((key, i) => [
            key,
            i < passed
              ? 'confirmed'
              : !day
                ? 'not_checked'
                : i < passed + warnings
                  ? 'unsupported'
                  : 'contradicted',
          ]),
        ),
        matches: ticker === 'KSTL' ? ['Possible subsidiary'] : [],
        confirmed: [],
      }),
    ),
    checks,
    findings,
    runId: 'sample-sweep',
    lastSweep: new Date().setHours(2, 14, 0, 0) / 1000,
    sync: {
      publicRequests: 41,
      localImports: 0,
      sources: [
        {
          sourceId: 'sec_edgar',
          claimCount: 25,
          cacheHit: false,
          check: { verdict: 'confirmed', notCheckedReason: null },
          affectedEntities: ['HFS'],
          publicIdentifier: '0000000032',
          unlinkedEntities: [],
        },
        {
          sourceId: 'gleif',
          claimCount: 2,
          cacheHit: true,
          check: { verdict: 'confirmed', notCheckedReason: null },
          affectedEntities: ['CRVN'],
          unlinkedEntities: ['CRVN'],
        },
        {
          sourceId: 'ecb_fx',
          claimCount: 1,
          cacheHit: true,
          check: { verdict: 'confirmed', notCheckedReason: null },
          rateWindow: {
            currencies: 'USD',
            start: '2026-09-01',
            end: '2026-09-30',
          },
        },
      ],
      blindSpots: [
        {
          detector: 'sync/filings',
          reason: 'No machine-readable filing.',
          affected_entities: ['LNDR'],
        },
      ],
    },
    lists: 2,
    sample: true,
    blindSpots: [
      {
        detector: 'sync/filings',
        reason: 'No machine-readable filing.',
        affected_entities: ['LNDR'],
      },
      {
        detector: 'sync/filings',
        reason: 'Six checks need structured data.',
        affected_entities: ['LNDR'],
      },
    ],
  };
}

export function watchlistMocks() {
  const data = overview();
  setTauriMockHandlers({
    watchlist_overview: () => data,
    list_finding_notes: () => [],
    shelf_import: () => {
      throw new Error('This sweep contains fictional companies only.');
    },
  });
  return () => setTauriMockHandlers({});
}

export function WatchlistFixture() {
  return (
    <Watchlist
      notices={0}
      onActivity={() => {}}
      onRefresh={() => {}}
      getSweepThread={async () => {
        throw new Error('Sweeps are disabled in this example.');
      }}
      openCompany={() => {}}
      onMatch={() => {}}
      onExplain={() => {}}
    />
  );
}
