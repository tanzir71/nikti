import type { Meta, StoryObj } from '@storybook/react-vite';
import type { ChartSpec, FetchReport } from '@contracts/index';
import { Chart } from '@/components/charts/chart';
import { Panel } from '@/ui';
import * as UI from '@/ui';

const report: FetchReport = {
  frame: {
    intent: 'trend',
    entities: [],
    metrics: ['gdp_growth_real'],
    concepts: [],
    periods: ['2019', '2024'],
    countries: ['SAU'],
    skill: null,
    sources: ['local', 'worldbank', 'imf'],
    confidence: 0.98,
  },
  receipts: [
    {
      source: 'worldbank',
      status: 'ok',
      rows: 6,
      asOf: '2026-09-29T00:00:00Z',
      message: null,
      licence: 'CC BY 4.0',
      attribution: 'World Bank, World Development Indicators',
    },
    {
      source: 'imf',
      status: 'cache_hit',
      rows: 6,
      asOf: '2026-09-29T00:00:00Z',
      message: null,
      licence: 'IMF terms',
      attribution: 'International Monetary Fund',
    },
  ],
  nextActions: [],
  offline: false,
};
const gap: FetchReport = {
  ...report,
  frame: {
    ...report.frame,
    entities: ['Aramco'],
    metrics: ['net_income'],
    countries: [],
    sources: ['local', 'sec_edgar'],
  },
  receipts: [
    {
      source: 'sec_edgar',
      status: 'empty',
      rows: 0,
      asOf: null,
      message: 'No matching SEC filer',
      licence: 'Public domain',
      attribution: 'U.S. Securities and Exchange Commission',
    },
  ],
  nextActions: [
    { action: 'attach_filing' },
    { action: 'import_workbook' },
    {
      action: 'rephrase',
      suggestion: 'Use the full legal name and fiscal year',
    },
  ],
};
const chart: ChartSpec = {
  id: 'gdp',
  supersedes: null,
  kind: 'line',
  title: 'Saudi Arabia real GDP growth',
  subtitle: null,
  x: { id: 'period', label: 'Year', unit: null },
  y: [{ id: 'growth', label: 'Growth', unit: '%' }],
  series: [
    {
      id: 'growth',
      label: 'GDP growth',
      kindOverride: null,
      axis: 0,
      points: [
        { x: '2022', xOrdinal: 2022, y: '7.51563', cardId: 'C1' },
        { x: '2023', xOrdinal: 2023, y: '0.50649', cardId: 'C2' },
        { x: '2024', xOrdinal: 2024, y: '2.04112', cardId: 'C3' },
      ],
    },
  ],
  annotations: [],
  palette: { name: 'categorical' },
  numberFormat: { unit: '%', decimals: null, preserveExact: true },
  sourceNote: 'World Bank · CC BY 4.0',
  cardIds: ['C1', 'C2', 'C3'],
};

const meta: Meta = { title: 'Workbench/Open data turn' };
export default meta;
type Story = StoryObj;
export const Empty: Story = {
  render: () => (
    <Panel>
      <Panel.Body>
        <div className="ui-empty">
          <strong>No evidence yet</strong>
          <p>Ask a question or attach a source.</p>
        </div>
      </Panel.Body>
    </Panel>
  ),
};
export const Loading: Story = {
  render: () => (
    <Panel>
      <Panel.Body>
        <UI.SourceBadge source="worldbank" status="fetching" />{' '}
        <UI.SourceBadge source="imf" status="queued" />
      </Panel.Body>
    </Panel>
  ),
};
export const ReceiptsComplete: Story = {
  render: () => (
    <Panel>
      <Panel.Body>
        <UI.InterpretationBar frame={report.frame} />
        <UI.ReceiptList receipts={report.receipts} />
      </Panel.Body>
    </Panel>
  ),
};
export const Gap: Story = { render: () => <UI.GapCard report={gap} /> };
export const GroundedAnswerWithChart: Story = {
  render: () => (
    <Panel>
      <Panel.Header>
        <strong>Verified public evidence</strong>
      </Panel.Header>
      <Panel.Body>
        <p>
          Saudi Arabia real GDP growth was <strong>2.04112%</strong> in 2024.{' '}
          <button className="ui-citation-chip">C3</button>
        </p>
        <div style={{ height: 300 }}>
          <Chart spec={chart} />
        </div>
        <UI.ReceiptList receipts={report.receipts} />
      </Panel.Body>
    </Panel>
  ),
};
export const RightToLeft: Story = {
  render: () => (
    <Panel>
      <Panel.Body>
        <p dir="auto">
          بلغ نمو الناتج المحلي الإجمالي الحقيقي في السعودية 2.04112% خلال 2024.
        </p>
        <UI.SourceBadge source="worldbank" status="ok" />
      </Panel.Body>
    </Panel>
  ),
};
export const Error: Story = {
  render: () => (
    <UI.GapCard
      report={{
        ...gap,
        receipts: [
          {
            ...gap.receipts[0],
            status: 'failed',
            message: 'Provider timed out',
          },
        ],
      }}
    />
  ),
};

export const GapCard: Story = { ...Gap };
export const InterpretationBar: Story = {
  render: () => <UI.InterpretationBar frame={report.frame} />,
};
export const ReceiptList: Story = {
  render: () => <UI.ReceiptList receipts={report.receipts} />,
};
export const SourceBadge: Story = {
  render: () => <UI.SourceBadge source="worldbank" status="ok" />,
};

export const EmptyDark: Story = { ...Empty, globals: { theme: 'dark' } };
export const LoadingDark: Story = { ...Loading, globals: { theme: 'dark' } };
export const ReceiptsCompleteDark: Story = {
  ...ReceiptsComplete,
  globals: { theme: 'dark' },
};
export const GapDark: Story = { ...Gap, globals: { theme: 'dark' } };
export const GroundedAnswerWithChartDark: Story = {
  ...GroundedAnswerWithChart,
  globals: { theme: 'dark' },
};
export const RightToLeftDark: Story = {
  ...RightToLeft,
  globals: { theme: 'dark' },
};
export const ErrorDark: Story = { ...Error, globals: { theme: 'dark' } };
export const GapCardDark: Story = { ...GapCard, globals: { theme: 'dark' } };
export const InterpretationBarDark: Story = {
  ...InterpretationBar,
  globals: { theme: 'dark' },
};
export const ReceiptListDark: Story = {
  ...ReceiptList,
  globals: { theme: 'dark' },
};
export const SourceBadgeDark: Story = {
  ...SourceBadge,
  globals: { theme: 'dark' },
};
