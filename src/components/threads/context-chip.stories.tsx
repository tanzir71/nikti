import type { Meta, StoryObj } from '@storybook/react-vite';
import type { ThreadContextView } from '@contracts/index';
import { ContextChip } from './context-chip';

const turn = '10000000-0000-4000-8000-000000000001';
const context: ThreadContextView = {
  state: {
    version: 2,
    subject: {
      entities: [{ value: { id: 'al-kuzama', name: 'Al Kuzama Trading Co.', origin: 'evidence' }, source: 'evidence', turn, salience: 3 }],
      metrics: ['net_profit', 'earnings_per_share'].map((value) => ({ value, source: 'evidence' as const, turn, salience: 3 })),
      periods: ['2025-12-31 FY', '2025-06-30 Q2'].map((value) => ({ value, source: 'evidence' as const, turn, salience: 3 })),
      countries: [], concepts: [],
    },
    focus: null,
    turns: [],
    pins: { entities: [], metrics: [], periods: [], countries: [], concepts: [] },
  },
  latestResolution: { original: 'What about its cash flow?', standalone: 'What about its cash flow?\nAbout: Al Kuzama Trading Co. · cash flow', frame: { intent: 'lookup', entities: ['Al Kuzama Trading Co.'], metrics: ['cash_flow'], periods: [], sources: [], countries: [], concepts: [], skill: null, confidence: 0.8 }, carried: [{ kind: 'entity', value: 'Al Kuzama Trading Co.', source: 'carried' }], routeHint: { kind: 'research' }, confidence: 0.8 },
};

const meta = { title: 'Threads/Context chip', component: ContextChip, args: { context, onPinsChange: () => undefined } } satisfies Meta<typeof ContextChip>;
export default meta;
type Story = StoryObj<typeof meta>;
export const CarriedContext: Story = {};
