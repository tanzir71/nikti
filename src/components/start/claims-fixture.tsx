// Frame 03 uses fictional records, with decisions kept inside this story.
import { Claims, type Claim, type Assessment } from '@/modules/claims/claims';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import type { Figure } from '@/modules/claims/explain';
import { ExplainDialog } from '@/modules/claims/explain';
import { useState } from 'react';

const inputs: [
  string,
  string,
  string,
  string,
  Assessment,
  string | null,
  string,
  string | null,
  string,
][] = [
  [
    'HFS',
    'Halden Freight Systems',
    'Gross margin expanded 210 basis points, driven by pricing',
    'Q3 call',
    'disputed',
    '130 of 210',
    '210',
    '210',
    'bps',
  ],
  [
    'CRVN',
    'Corvane Semiconductor',
    'No change in the auditor relationship is expected',
    'Q2 call',
    'contradicted',
    '8-K 4.01',
    '0',
    '1',
    'changes',
  ],
  [
    'KSTL',
    'Kestrel Payments',
    'Net debt to EBITDA of 2.1x at quarter end',
    'Press release',
    'disputed',
    '2.6x filed',
    '2.1',
    '2.6',
    'x',
  ],
  [
    'MRDA',
    'Meridia Health',
    'FY2025 equity of $6,920.0M',
    'Annual report',
    'contradicted',
    '−$184.7M',
    '6920.0',
    '6735.3',
    'USD M',
  ],
  [
    'BWU',
    'Brightwater Utilities',
    'No single customer above 10% of revenue',
    '10-K',
    'contradicted',
    '12.4%',
    '10',
    '12.4',
    '%',
  ],
  [
    'HFS',
    'Halden Freight Systems',
    'All 14 depots are fully operational',
    'IR call',
    'unverified',
    'No filing',
    '14',
    null,
    'depots',
  ],
  [
    'CRVN',
    'Corvane Semiconductor',
    'The new line will open next quarter',
    'Investor deck',
    'unverified',
    'Awaiting filing',
    '1',
    null,
    'lines',
  ],
  [
    'CRVN',
    'Corvane Semiconductor',
    'Order backlog grew 18% year on year',
    'Investor deck',
    'supported',
    null,
    '18',
    '18',
    '%',
  ],
  [
    'TSLE',
    'Tessel Energy',
    'Dividend covered 1.8x by free cash flow',
    'Q3 call',
    'supported',
    null,
    '1.8',
    '1.8',
    'x',
  ],
  [
    'BWU',
    'Brightwater Utilities',
    'Capex guidance of $410M to $430M for the year',
    'Q3 call',
    'supported',
    null,
    '418',
    '418',
    'USD M',
  ],
];

export function exampleClaims(): Claim[] {
  return inputs.map(
    ([ticker, company, title, source, verdict, gap, value, filed, unit], i) => {
      const id = 'assertion/' + i;
      const statement = {
        id,
        source,
        value,
        unit,
        documentId: i === 0 ? 'call/briefing' : 'statement-' + i,
        page: 0,
        scale: null,
        currency: null,
        basis: null,
      };
      return {
        id,
        title,
        company,
        ticker,
        entityId: ticker,
        modelId: i === 0 ? 'computed.gross_margin' : 'metric-' + i,
        measure: i === 0 ? 'Gross margin change' : undefined,
        period: i === 3 ? 'FY2025' : i === 1 ? 'Q2 FY26' : 'Q3 FY26',
        statement,
        filing:
          filed === null
            ? null
            : {
                ...statement,
                id: 'filed-' + i,
                documentId: 'filing-' + i,
                source: '10-Q',
                page: 27,
                value: filed,
              },
        cause:
          i === 0
            ? 'A longer useful life for tractors cut depreciation by $14.2M, about 130 basis points.'
            : null,
        reading:
          i === 0
            ? 'Pricing explains about 60 basis points. The claim leaves out the larger cause.'
            : null,
        verdict,
        gap,
        tracked: i === 6,
        fingerprint: 'example-' + i,
        decisions: [],
        checks: (i === 0
          ? [
              ['Claim against source figure', 'Pass'],
              ['Cross-source XBRL against PDF', 'Pass'],
              ['Bridge components sum to the total', 'Pass'],
              ['Claim wording against cause', 'Mismatch'],
            ]
          : [
              [
                'Claim against source',
                filed === null
                  ? 'Not checked'
                  : filed === value
                    ? 'Pass'
                    : 'Mismatch',
              ],
            ]
        ).map(([title, verdict]) => ({ title, verdict, reason: null })),
      };
    },
  );
}

export function claimMocks() {
  const items = exampleClaims();
  function get(args: unknown) {
    const item = items.find(c => c.id === (args as { id: string }).id);
    if (!item) throw new Error('Select a sample claim.');
    return item;
  }
  setTauriMockHandlers({
    claims_list: () => ({ items: [...items], checkCount: 14 }),
    claim_detail: get,
    claim_decide: args => {
      const { verdict, note } = args as { verdict: string; note: string };
      const row = get(args);
      const next = {
        ...row,
        decisions: [
          {
            assessment: verdict,
            author: 'local-user',
            current: true,
            note,
            at: Math.floor(Date.now() / 1000),
          },
          ...row.decisions,
        ],
      };
      items[items.indexOf(row)] = next;
      return next;
    },
    explain_value: args => {
      const id = (args as { factId: string }).factId;
      const row = items.find(c => c.filing?.id === id || c.statement.id === id);
      const source = row?.statement.id === id ? row.statement : row?.filing;
      if (!row || !source) throw new Error('No source in the sample.');
      const figure: Figure = {
        ...source,
        document: source.documentId,
        name: row.company,
        company: row.entityId,
        model: row.modelId,
        label: row.measure || row.title,
        inputs: [],
        period: row.period,
        basis: 'Reported',
        currency: 'USD',
        restated: false,
      };
      return {
        figure,
        formula:
          source === row.statement
            ? 'Quoted from the example statement.'
            : 'Reported in the example filing.',
        statement: source === row.statement ? row.title : undefined,
        inputs: [],
        claims: 1,
        reports: [],
        comparisons: [],
      };
    },
    run_ledger_checks: () => {
      throw new Error('This example uses saved checks.');
    },
    export_claims: () => false,
  });
  return () => setTauriMockHandlers({});
}
export function ClaimsFixture() {
  const [id, explain] = useState<string>();
  return (
    <>
      <Claims
        notices={0}
        onActivity={() => {}}
        onRefresh={() => {}}
        onExplain={explain}
        onThread={() => {}}
        onPlan={async () => {
          throw new Error('Call plans are unavailable in this example.');
        }}
      />
      {id && <ExplainDialog id={id} onClose={() => explain(undefined)} />}
    </>
  );
}
