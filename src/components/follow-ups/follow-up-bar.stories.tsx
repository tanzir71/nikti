import type { FollowUp } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';

import { FollowUpBar } from './follow-up-bar';

const ready: FollowUp = {
  id: 'ready-coverage',
  label: 'Show available evidence',
  detail: 'Open the local coverage view without fetching or using the model.',
  category: 'explore',
  action: { kind: 'open', surface: { kind: 'coverage', entityId: null } },
  readiness: { state: 'ready', expected: 'twelve verified cards' },
  cost: 'instant',
  templateId: 'story.ready.coverage',
};

const unlockable: FollowUp = {
  id: 'unlock-peers',
  label: 'Compare Meridian Materials',
  detail: 'Choose comparable companies, then run the peer comparison.',
  category: 'compare',
  action: {
    kind: 'run_skill',
    skillId: 'peer_comparison',
    request: 'Compare Meridian Materials with the selected peers.',
    params: { entityId: 'meridian-materials' },
  },
  readiness: {
    state: 'unlockable',
    needs: 'pick peers',
    unlock: { kind: 'open', surface: { kind: 'peer_picker', entityId: 'meridian-materials' } },
  },
  cost: 'local',
  templateId: 'story.unlock.peers',
};

const needsModel: FollowUp = {
  id: 'model-wording',
  label: 'Improve the wording',
  detail: 'Rephrase one verified document slot without changing any figure.',
  category: 'produce',
  action: {
    kind: 'ask',
    text: 'Improve the verified wording.',
    frame: null,
  },
  readiness: { state: 'needs_model' },
  cost: 'model',
  templateId: 'story.model.wording',
};

const monitor: FollowUp = {
  id: 'monitor',
  label: 'Run surveillance again',
  detail: 'Replay the pinned local snapshot and compare the results.',
  category: 'monitor',
  action: { kind: 'surveillance', step: 'replay' },
  readiness: { state: 'ready', expected: 'one pinned snapshot' },
  cost: 'local',
  templateId: 'story.monitor.replay',
};

const meta = {
  title: 'Guided UX/Follow-up bar',
  component: FollowUpBar,
  args: {
    threadId: 'story-thread',
    anchorId: 'story-anchor',
    latest: true,
    onRun: async () => undefined,
  },
} satisfies Meta<typeof FollowUpBar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const ReadyOnly: Story = { args: { followUps: [ready, monitor] } };

export const MixedReadiness: Story = {
  args: { followUps: [ready, unlockable, needsModel, monitor] },
};

export const Unlockable: Story = { args: { followUps: [unlockable, ready] } };

export const NeedsModel: Story = { args: { followUps: [needsModel, ready] } };

export const CollapsedHistory: Story = {
  args: { followUps: [ready, unlockable, monitor], latest: false },
};

export const KeyboardFocus: Story = {
  args: { followUps: [ready, monitor] },
  parameters: {
    docs: { description: { story: 'Use Alt+1 or Alt+2 to run the corresponding visible action.' } },
  },
};

export const RightToLeftEntity: Story = {
  args: {
    followUps: [
      {
        ...ready,
        id: 'rtl-company',
        label: 'راجع شركة النور للأسمنت',
        detail: 'افتح الأدلة المحلية المتاحة لهذه الشركة.',
      },
      monitor,
    ],
  },
  decorators: [(StoryComponent) => <div dir="rtl"><StoryComponent /></div>],
};
