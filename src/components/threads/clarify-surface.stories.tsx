import type { Meta, StoryObj } from '@storybook/react-vite';
import type { ThreadContextView } from '@contracts/index';
import { ClarifySurface } from './clarify-surface';

const turn = '10000000-0000-4000-8000-000000000001';
const context: ThreadContextView = {
  state: {
    version: 1,
    focus: null,
    turns: [],
    pins: {
      entities: [],
      metrics: [],
      periods: [],
      countries: [],
      concepts: [],
    },
    subject: {
      entities: [
        {
          value: {
            id: 'al-kuzama',
            name: 'Al Kuzama Trading Co.',
            origin: 'evidence',
          },
          source: 'evidence',
          turn,
          salience: 3,
        },
      ],
      metrics: ['net_profit', 'earnings_per_share'].map(value => ({
        value,
        source: 'evidence' as const,
        turn,
        salience: 3,
      })),
      periods: ['2025-12-31 FY', '2025-06-30 Q2'].map(value => ({
        value,
        source: 'evidence' as const,
        turn,
        salience: 3,
      })),
      countries: [],
      concepts: [],
    },
  },
  latestResolution: null,
};
const meta = {
  title: 'Threads/Clarify surface',
  component: ClarifySurface,
  args: {
    context,
    suggestion: 'Choose the company, metric, and period you meant.',
    onUse: () => undefined,
    onClose: () => undefined,
  },
} satisfies Meta<typeof ClarifySurface>;
export default meta;
type Story = StoryObj<typeof meta>;
export const Default: Story = {};
export const ChooseCompany: Story = {
  args: {
    candidates: [
      { name: 'Halden Freight Systems', id: 'HFS', source: 'local' },
      { name: 'Halden Freight Holdings', id: 'HFH', source: 'sec_edgar' },
    ],
    suggestion: 'Choose the company you mean. Check its name and identifier.',
  },
};
export const ChooseCompanyDark: Story = {
  ...ChooseCompany,
  globals: { theme: 'dark' },
};
export const MissingContext: Story = {
  args: { context: null, hasDraft: true },
};
