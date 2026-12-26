import type { Meta, StoryObj } from '@storybook/react-vite';

import { DocumentJobPanel } from '@/components/workbench/outputs-segment';
import type { DocumentJobInfo, DocumentProgress } from '@/lib/ipc';

const baseJob: DocumentJobInfo = {
  id: '00000000-0000-4000-8000-000000000701',
  threadId: '00000000-0000-4000-8000-000000000702',
  template: 'integrity_review',
  depth: 'full',
  scope: { kind: 'thread' },
  formats: ['pdf'],
  improveWording: false,
  targetNodeId: null,
  plan: null,
  state: 'planned',
  phase: 'plan',
  artifactV1: null,
  artifactV2: null,
};

const progress = (phase: string, done: number, total = 8, etaSeconds: number | null = null): DocumentProgress => ({
  jobId: baseJob.id,
  phase,
  done,
  total,
  nodeId: null,
  etaSeconds,
});

const meta = {
  title: 'Guided UX/Document job panel',
  component: DocumentJobPanel,
  args: { job: baseJob, progress: progress('plan', 0), onStop: () => undefined },
} satisfies Meta<typeof DocumentJobPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Planning: Story = {};
export const Producing: Story = { args: { job: { ...baseJob, state: 'running', phase: 'produce' }, progress: progress('produce', 1) } };
export const DeterministicDraftDelivered: Story = { args: { job: { ...baseJob, state: 'delivered', phase: 'render', artifactV1: '00000000-0000-4000-8000-000000000703' }, progress: progress('render', 8) } };
export const EnrichingWithEta: Story = { args: { job: { ...baseJob, state: 'enriching', phase: 'enrich', artifactV1: '00000000-0000-4000-8000-000000000703', improveWording: true }, progress: progress('enrich', 7, 18, 122) } };
export const StoppedPartial: Story = { args: { job: { ...baseJob, state: 'cancelled', phase: 'stopped', artifactV1: '00000000-0000-4000-8000-000000000703', artifactV2: '00000000-0000-4000-8000-000000000704', improveWording: true }, progress: progress('stopped', 11, 18, 0) } };
export const FailedWithLog: Story = { args: { job: { ...baseJob, state: 'failed', phase: 'render' }, progress: progress('render', 7), error: 'PPTX structure validation failed: chart relationship target is missing.' } };
