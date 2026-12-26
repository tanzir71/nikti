// Fictional observations for frame 06. The Storybook host supplies all data.
import { useState } from 'react';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import { CompanyPage, type Profile } from '@/modules/company/company';
import { ExplainDialog, type Figure } from '@/modules/claims/explain';
import { exampleClaims } from './claims-fixture';
import { Dialog } from '@/ui';

const company = 'HFS';
const name = 'Halden Freight Systems';
const periods = [
  'Q4 FY23',
  'Q1 FY24',
  'Q2 FY24',
  'Q3 FY24',
  'Q4 FY24',
  'Q1 FY25',
  'Q2 FY25',
  'Q3 FY25',
  'Q4 FY25',
  'Q1 FY26',
  'Q2 FY26',
  'Q3 FY26',
];
const series: [string, string, string, number, number[]][] = [
  [
    'income_statement.revenue',
    'Revenue',
    'USD',
    6,
    [
      1260, 1274, 1308, 1360, 1397, 1422, 1481, 1520.4, 1546, 1560, 1592,
      1628.4,
    ],
  ],
  [
    'computed.gross_margin',
    'Gross margin',
    '%',
    0,
    [31, 30.8, 31.1, 31.4, 31.2, 31, 31.4, 31.4, 31.3, 31.6, 31.9, 33.5],
  ],
  [
    'ratios.net_debt_to_ebitda',
    'Net debt to EBITDA',
    'x',
    0,
    [3.1, 3, 2.9, 2.8, 2.7, 2.7, 2.6, 2.5, 2.5, 2.4, 2.4, 2.3],
  ],
  [
    'cash_flow.free_cash_flow',
    'Free cash flow',
    'USD',
    6,
    [72, 65, 81, 78, 86, 82, 91, 85.2, 84, 89, 93, 96.2],
  ],
];

function profile(): Profile {
  const figures = series.flatMap(([model, label, unit, scale, values]) =>
    values.map(
      (value, i): Figure => ({
        company,
        name,
        model,
        label,
        unit,
        scale,
        period: periods[i],
        value: String(value),
        id: model + '/' + i,
        source: '10-Q',
        page: 27,
        basis: 'Consolidated',
        currency: 'USD',
        restated: false,
        document: 'filing-' + i,
        inputs:
          model === 'computed.gross_margin'
            ? ['gross/' + i, 'income_statement.revenue/' + i]
            : [],
      }),
    ),
  );
  const selected = figures.find(f => f.id === 'computed.gross_margin/11')!;
  const peers: [string, string, string, string][] = [
    ['HFS', name, '33.5', '9'],
    ['NVK', 'Norvik Transport', '30.1', '7'],
    ['CTL', 'Castell Logistics', '29.4', '7'],
    ['ARD', 'Ardent Lines', '31.8', '8'],
    ['PLM', 'Pellam Carriers', '28.7', '6'],
  ];
  for (const [company, name, margin, years] of peers) {
    const row = {
      ...selected,
      company,
      name,
      document: company === 'HFS' ? 'filing-11' : 'filing-' + company,
      inputs: [],
    };
    if (company !== 'HFS')
      figures.push({ ...row, id: 'margin/' + company, value: margin });
    figures.push({
      ...row,
      model: 'tractor_life',
      id: 'lifetime/' + company,
      label: 'Tractor life',
      unit: 'years',
      page: 41,
      value: years,
    });
  }
  return {
    id: company,
    name,
    ticker: company,
    exchange: 'NYSE',
    figures,
    annual: {
      'income_statement.revenue/11': '+7.1% on a year',
      'computed.gross_margin/11': '+210 bp on a year',
      'ratios.net_debt_to_ebitda/11': '−0.2x on a year',
      'cash_flow.free_cash_flow/11': '+12.9% on a year',
    },
    calls: [
      {
        id: 'briefing',
        title: 'Q3 pricing',
        kind: 'copilot',
        at: Date.UTC(2026, 11, 23, 12) / 1000,
        status: 'completed',
        transcript: true,
      },
    ],
    documents: [11, 10].map(i => ({
      id: 'filing-' + i,
      filing: true,
      at: Date.UTC(2026, i === 11 ? 11 : 8, 23, 12) / 1000,
      pages: 62,
      period: periods[i],
      name: i === 11 ? '10-Q, 23 Dec' : '10-Q, useful life',
    })),
    changes: [
      {
        section: 'Note 4',
        beforePages: [13],
        afterPages: [14],
        kind: 'New policy',
        before: 'Useful life of tractors is 7 years.',
        after: 'Useful life of tractors revised from 7 to 9 years.',
      },
      {
        section: 'MD&A',
        beforePages: [26],
        afterPages: [27],
        kind: 'Reworded',
        before: 'Pricing drove the margin increase.',
        after: 'Pricing and the depreciation adjustment increased margin.',
      },
      {
        section: 'Risk factors',
        afterPages: [31],
        kind: 'Added',
        before: null,
        after: 'Driver costs may affect freight rates.',
      },
    ],
  };
}

export function companyMocks() {
  const data = profile();
  const claims = exampleClaims().filter(c => c.entityId === company);
  setTauriMockHandlers({
    company_profile: () => data,
    claims_list: () => ({ items: claims, checkCount: 14 }),
    claim_detail: args =>
      claims.find(c => c.id === (args as { id: string }).id),
    explain_value: args => {
      const figure = data.figures.find(
        f => f.id === (args as { factId: string }).factId,
      );
      if (!figure) throw new Error('No sample record.');
      const margin = figure.id === 'computed.gross_margin/11';
      const inputs: Figure[] = margin
        ? [
            {
              ...figure,
              id: 'gross/11',
              model: 'income_statement.gross_profit',
              label: 'Gross profit',
              value: '545.5',
              scale: 6,
              unit: 'USD',
              inputs: [],
            },
            data.figures.find(f => f.id === 'income_statement.revenue/11')!,
          ]
        : [];
      return {
        figure,
        inputs,
        formula: margin
          ? 'Gross profit ÷ revenue × 100, rounded to two decimal places.'
          : 'Reported in the example filing.',
        comparisons: margin ? ['Matches the reported XBRL figure.'] : [],
        claims: margin ? 1 : 0,
        reports: margin ? ['Halden Freight review'] : [],
      };
    },
  });
  return () => setTauriMockHandlers({});
}

export function CompanyFixture() {
  const [id, explain] = useState<string>();
  const [detail, show] = useState<string>();
  return (
    <>
      <CompanyPage
        id={company}
        notices={0}
        onActivity={() => {}}
        onRefresh={() => {}}
        freshness={{
          status: 'Current',
          nextPeriod: 'Q4 FY26',
          expected: '10-K, late February',
          lagDays: 58,
        }}
        onPlan={async () => {
          throw new Error('Calls are disabled in this example.');
        }}
        onExplain={explain}
        openCompany={show}
        openDocument={(doc, page) =>
          show(doc + (page ? ' · page ' + page : ''))
        }
        openCall={show}
        planCall={() => show('Call plan')}
        onAsk={show}
      />
      {id && <ExplainDialog id={id} onClose={() => explain(undefined)} />}
      {detail && (
        <Dialog title={detail} onClose={() => show(undefined)}>
          <p>
            Fictional example. No source documents or external services are
            connected.
          </p>
        </Dialog>
      )}
    </>
  );
}
