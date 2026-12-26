import type { Meta, StoryObj } from '@storybook/react-vite';
import { deviceMocks } from '@/components/start/settings-fixture';
import { SourceAccess } from './source-access';

const meta = {
  title: 'Threads/Review public source access',
  component: SourceAccess,
  beforeEach: deviceMocks,
  args: { id: 'gdelt_doc', sample: false, close: () => undefined },
} satisfies Meta<typeof SourceAccess>;
export default meta;
type Story = StoryObj<typeof meta>;
export const Review: Story = {};
export const ReviewDark: Story = { globals: { theme: 'dark' } };
export const Sample: Story = { args: { sample: true } };
