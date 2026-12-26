import type { FollowUp, InferenceStatus } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';

import { StartScreen } from '@/components/shell/app-shell';
import type { CompanyIdea, StartModel } from '@/lib/ipc';

const inference: InferenceStatus = {
  state: 'ready',
  message: 'Local model ready',
  providerLabel: 'LM Studio',
  providerTier: 'local',
  model: 'Qwen3.5-9B',
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: [],
  contextLength: 32_768,
  plainChatAvailable: true,
  jsonSchemaAvailable: true,
  toolCallingAvailable: true,
  toolCallShape: 'openai',
  checkedAt: 1_791_091_200,
};


const ready = (id: string, label: string): FollowUp => ({
  id,
  label,
  detail: 'Open a cited local analysis in a new thread.',
  category: 'explore',
  action: { kind: 'ask', text: `${label} and show the cited evidence.`, frame: null },
  readiness: { state: 'ready', expected: 'cited evidence or a gap card' },
  cost: 'local',
  templateId: `story.${id}`,
});

function idea(id: string, name: string, sector: string, reason: string, badge: CompanyIdea['badge'], sample = false): StartModel['ideas']['ideas'][number] {
  return {
    kind: 'idea',
    idea: {
      id,
      entity: { id: `entity-${id}`, name, nameAr: null, sector, symbol: null, sample },
      reason: [{ kind: 'text', text: reason }],
      badge,
      primary: ready(`primary-${id}`, sample ? 'Open sample' : 'What changed'),
      more: [],
      why: [{ family: sample ? 'Sample' : 'Fresh data', text: reason, source: sample ? 'Bundled fictional workspace' : 'Local workspace', asOf: 1_791_091_200, private: true }],
      score: { trend: '0.2', data: '0.5', relation: '0.4', personal: '0.3', topicMatch: '0', total: '0.41' },
    },
  };
}

const returningIdeas: StartModel['ideas']['ideas'] = [
  idea('meridian', 'Example Meridian Materials', 'Materials', 'Receivables grew faster than revenue in FY2024.', 'flag'),
  idea('horizon', 'Example Horizon Logistics', 'Transportation', 'Debt due within one year reached 55.8% on 30 Sep.', 'your_work'),
  idea('cedar', 'Example Cedar Retail', 'Consumer', 'A new FY2024 filing was indexed on Friday.', 'new_filing'),
  idea('riyadh', 'Riyadh Digital Services', 'Software', 'News coverage measured 2.8× its 90-day weekly median.', 'trending'),
  idea('najd', 'Najd Packaging', 'Materials', 'Three disclosures were published this week.', 'disclosures'),
  idea('coast', 'Coastline Healthcare', 'Healthcare', 'Wikipedia views measured 2.2× their recent weekly median.', 'new_to_you'),
];

function model(overrides: Partial<StartModel> = {}): StartModel {
  return {
    statusLine: { text: [{ kind: 'text', text: 'Since Thursday: two companies linked to your work have new disclosures, and one new flag.' }], tone: 'attention' },
    notice: null,
    resume: { threadId: '00000000-0000-4000-8000-000000000801', title: 'Meridian integrity review', openItems: 'Three open questions', updatedAt: 1_791_091_200 },
    ideas: { ideas: returningIdeas, page: 0, hasMore: true, mix: 'mixed', computedAt: 1_791_091_200, sourcesAsOf: [{ source: 'Local workspace', asOf: 1_791_091_200 }] },
    moreWays: [],
    availability: { entityCount: 18, factCount: 412, documentCount: 27, offline: false },
    sample: { active: false, available: true },
    composerPlaceholder: 'Ask about a company, paste figures to check, or type @ to pick a company…',
    ...overrides,
  };
}

const firstRun = model({
  statusLine: { text: [{ kind: 'text', text: 'No files needed. Here are companies in the news this week. Ideas get more personal as you work.' }], tone: 'calm' },
  notice: null,
  resume: null,
  ideas: { ideas: returningIdeas.map((tile) => tile.kind === 'idea' ? { ...tile, idea: { ...tile.idea, badge: 'trending' as const } } : tile), page: 0, hasMore: true, mix: 'trends_only', computedAt: 1_791_091_200, sourcesAsOf: [{ source: 'GDELT DOC', asOf: 1_791_091_200 }] },
  availability: { entityCount: 0, factCount: 0, documentCount: 0, offline: false },
});

const offline = model({
  statusLine: { text: [{ kind: 'text', text: "You're offline. Try the sample, add companies you follow, or paste figures to check." }], tone: 'calm' },
  notice: { text: "Offline: public trends will load when you're back online.", action: { kind: 'open', surface: { kind: 'sources' } }, dismissKey: 'offline' },
  resume: null,
  ideas: {
    ideas: [
      idea('sample-meridian', 'Example Meridian Materials', 'Materials', 'Three annual periods and planted integrity issues are ready offline.', 'sample', true),
      idea('sample-horizon', 'Example Horizon Logistics', 'Transportation', 'A maturity profile and related-party links are ready offline.', 'sample', true),
      idea('sample-cedar', 'Example Cedar Retail', 'Consumer', 'A cross-source disagreement is ready offline.', 'sample', true),
      { kind: 'add_companies', action: ready('add', 'Add companies you follow') },
      { kind: 'paste_figures', action: ready('paste', 'Paste figures to check') },
      { kind: 'create_report', action: ready('report', 'Create a report') },
    ],
    page: 0,
    hasMore: false,
    mix: 'sample',
    computedAt: 1_791_091_200,
    sourcesAsOf: [],
  },
  availability: { entityCount: 3, factCount: 62, documentCount: 9, offline: true },
});

const sample = model({
  statusLine: { text: [{ kind: 'text', text: 'Sample workspace: fictional data, kept apart from yours.' }], tone: 'calm' },
  resume: null,
  ideas: { ...offline.ideas, mix: 'sample' },
  sample: { active: true, available: true },
});

const ideasOff = model({
  notice: { text: 'Ideas are off.', action: { kind: 'open', surface: { kind: 'idea_sheet', entityId: null } }, dismissKey: 'ideas-off' },
});

const meta = {
  title: 'Guided UX/Start screen',
  component: StartScreen,
  args: {
    loading: false,
    inference,
    onStart: async () => undefined,
    onOpenModel: () => undefined,
    onOpenGuide: () => undefined,
    onOpenSources: () => undefined,
    onOpenIdeasSettings: () => undefined,
    onResume: () => undefined,
    guidedSurface: null,
    onOpenReport: () => undefined,
    onOpenSample: () => undefined,
    settingsRevision: 0,
    initialStartModel: model(),
  },
  parameters: { layout: 'fullscreen' },
} satisfies Meta<typeof StartScreen>;

export default meta;
type Story = StoryObj<typeof meta>;

export const ReturningWithNews: Story = {};
export const ReturningWithoutNews: Story = { args: { initialStartModel: model({ statusLine: { text: [{ kind: 'text', text: 'Nothing new for your companies since yesterday.' }], tone: 'calm' } }) } };
export const FirstRunOnline: Story = { args: { initialStartModel: firstRun } };
export const FirstRunOffline: Story = { args: { initialStartModel: offline } };
export const LocalPortfolio: Story = { args: { initialStartModel: model({ statusLine: { text: [{ kind: 'text', text: 'Your portfolio: one new finding.' }], tone: 'attention' } }) } };
export const SampleActive: Story = { args: { initialStartModel: sample } };
export const IdeasTurnedOff: Story = { args: { initialStartModel: ideasOff } };
export const WhyThisPopover: Story = { args: { initialStartModel: model(), initialWhyIdeaId: 'meridian' } };
export const MoreWaysExpanded: Story = { args: { initialStartModel: model(), initialMoreWaysOpen: true } };
export const NewIdeasAvailable: Story = { args: { initialStartModel: model(), initialNewIdeasAvailable: true } };
export const KeyboardNavigation: Story = { args: { initialStartModel: model() }, parameters: { docs: { description: { story: 'Focus an idea and use the arrow keys; press ? to open its explanation.' } } } };
export const ArabicCompanyNames: Story = {
  args: {
    initialStartModel: model({
      ideas: {
        ...model().ideas,
        ideas: [idea('arabic', 'شركة النور للمواد', 'المواد الأساسية', 'نُشر التقرير السنوي لعام 2024 يوم الخميس.', 'new_filing'), ...returningIdeas.slice(1)],
      },
    }),
  },
  decorators: [(Story) => <div dir="rtl"><Story /></div>],
};
