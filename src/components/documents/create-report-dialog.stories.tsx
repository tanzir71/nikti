import type { Meta, StoryObj } from '@storybook/react-vite';

import type { DocumentPlanInfo, PlannedDocumentNode } from '@/lib/ipc';

import { CreateReportDialog } from './create-report-dialog';

const readyNode = (id: string, number: string, title: string): PlannedDocumentNode => ({
  id,
  number,
  title,
  state: 'ready',
  producers: ['trend_analysis'],
  slotCount: 3,
  wouldContain: title,
  unlock: null,
  children: [],
});

const allReady: DocumentPlanInfo = {
  template: 'integrity_review',
  depth: 'full',
  nodes: [
    readyNode('summary', '1', 'Executive summary'),
    readyNode('financials', '4', 'Financial performance'),
    readyNode('integrity', '7', 'Integrity checks'),
  ],
  estimatedPagesMin: 24,
  estimatedPagesMax: 31,
  ready: 3,
  partial: 0,
  stub: 0,
  fingerprint: 'story-ready',
};

const mixed: DocumentPlanInfo = {
  ...allReady,
  nodes: [
    readyNode('summary', '1', 'Executive summary'),
    { ...readyNode('covenants', '5.5', 'Covenants'), state: 'partial', unlock: { kind: 'ask', text: 'Attach the facility agreement', frame: null } },
    { ...readyNode('peers', '9', 'Peer comparison'), state: 'stub', slotCount: 0, unlock: { kind: 'open', surface: { kind: 'peer_picker', entityId: 'sample-meridian-materials' } } },
  ],
  ready: 1,
  partial: 1,
  stub: 1,
  fingerprint: 'story-mixed',
};

const offline: DocumentPlanInfo = {
  ...mixed,
  nodes: [
    readyNode('summary', '1', 'Executive summary'),
    { ...readyNode('market', '10', 'Market and sector context'), state: 'stub', slotCount: 0, producers: ['world_bank', 'imf'], unlock: { kind: 'next', action: { action: 'enable_source', connectorId: 'world_bank' } } },
  ],
  ready: 1,
  partial: 0,
  stub: 1,
  fingerprint: 'story-offline',
};

const meta = {
  title: 'Guided UX/Create report dialog',
  component: CreateReportDialog,
  args: {
    entityId: 'sample-meridian-materials',
    modelReady: true,
    onClose: () => undefined,
    onConfirm: () => undefined,
  },
} satisfies Meta<typeof CreateReportDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

export const AllReady: Story = {
  args: { onPlan: async () => allReady },
};

export const MixedWithUnlocks: Story = {
  args: { onPlan: async () => mixed },
};

export const OfflinePublicSection: Story = {
  args: { modelReady: false, onPlan: async () => offline },
};
