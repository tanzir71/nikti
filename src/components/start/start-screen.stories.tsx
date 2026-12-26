import { WorkflowFixture, workflowMocks } from './workflow-fixture';
import { GraphFixture, graphMocks } from './graph-fixture';
import { ReportFixture, reportMocks } from './report-fixture';
import { CompanyFixture, companyMocks } from './company-fixture';
import { ClaimsFixture, claimMocks } from './claims-fixture';
import { WatchlistFixture, watchlistMocks } from './watchlist-fixture';
import { LibraryFixture, libraryMocks } from './library-fixture';
import { DeviceSettings } from '@/modules/settings/settings';
import { deviceMocks } from './settings-fixture';
import { callMocks, CallsFixture, type CallFrame } from './calls-fixture';
import { useState, type ComponentProps } from 'react';
import { ReviewFixture, reviewMocks } from './review-fixture';
import { TopBar } from '@/app/top-bar';
import { Sidebar } from '@/app/sidebar';
import { useSidebarLayout } from '@/app/use-sidebar-layout';
import type { DeskData } from '@/modules/desk/data';
import type {
  FollowUp,
  InferenceStatus,
  ThreadSummary,
} from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { fireEvent, within } from 'storybook/test';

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
  action: {
    kind: 'ask',
    text: `${label} and show the cited evidence.`,
    frame: null,
  },
  readiness: { state: 'ready', expected: 'cited evidence or a gap card' },
  cost: 'local',
  templateId: `story.${id}`,
});

function idea(
  id: string,
  name: string,
  sector: string,
  reason: string,
  badge: CompanyIdea['badge'],
  sample = false,
): StartModel['ideas']['ideas'][number] {
  return {
    kind: 'idea',
    idea: {
      id,
      entity: {
        id: `entity-${id}`,
        name,
        nameAr: null,
        sector,
        symbol: null,
        sample,
      },
      reason: [{ kind: 'text', text: reason }],
      badge,
      primary: ready(`primary-${id}`, sample ? 'Open sample' : 'What changed'),
      more: [],
      why: [
        {
          family: sample ? 'Sample' : 'Fresh data',
          text: reason,
          source: sample ? 'Bundled fictional workspace' : 'Local workspace',
          asOf: 1_791_091_200,
          private: true,
        },
      ],
      score: {
        trend: '0.2',
        data: '0.5',
        relation: '0.4',
        personal: '0.3',
        topicMatch: '0',
        total: '0.41',
      },
    },
  };
}

const returningIdeas: StartModel['ideas']['ideas'] = [
  idea(
    'meridian',
    'Example Meridian Materials',
    'Materials',
    'Receivables grew faster than revenue in FY2024.',
    'flag',
  ),
  idea(
    'horizon',
    'Example Horizon Logistics',
    'Transportation',
    'Debt due within one year reached 55.8% on 30 Sep.',
    'your_work',
  ),
  idea(
    'cedar',
    'Example Cedar Retail',
    'Consumer',
    'A new FY2024 filing was indexed on Friday.',
    'new_filing',
  ),
  idea(
    'riyadh',
    'Riyadh Digital Services',
    'Software',
    'News coverage measured 2.8× its 90-day weekly median.',
    'trending',
  ),
  idea(
    'najd',
    'Najd Packaging',
    'Materials',
    'Three disclosures were published this week.',
    'disclosures',
  ),
  idea(
    'coast',
    'Coastline Healthcare',
    'Healthcare',
    'Wikipedia views measured 2.2× their recent weekly median.',
    'new_to_you',
  ),
];

function model(overrides: Partial<StartModel> = {}): StartModel {
  return {
    statusLine: {
      text: [
        {
          kind: 'text',
          text: 'Since Thursday: two companies linked to your work have new disclosures, and one new flag.',
        },
      ],
      tone: 'attention',
    },
    notice: null,
    resume: {
      threadId: '00000000-0000-4000-8000-000000000801',
      title: 'Meridian integrity review',
      openItems: 'Three open questions',
      updatedAt: 1_791_091_200,
    },
    ideas: {
      ideas: returningIdeas,
      page: 0,
      hasMore: true,
      mix: 'mixed',
      computedAt: 1_791_091_200,
      sourcesAsOf: [{ source: 'Local workspace', asOf: 1_791_091_200 }],
    },
    moreWays: [],
    availability: {
      entityCount: 18,
      factCount: 412,
      documentCount: 27,
      offline: false,
    },
    sample: { active: false, available: true },
    composerPlaceholder:
      'Ask about a company, paste figures to check, or type @ to pick a company…',
    ...overrides,
  };
}

const firstRun = model({
  statusLine: {
    text: [
      {
        kind: 'text',
        text: 'No files needed. Here are companies in the news this week. Ideas get more personal as you work.',
      },
    ],
    tone: 'calm',
  },
  notice: null,
  resume: null,
  ideas: {
    ideas: returningIdeas.map(tile =>
      tile.kind === 'idea'
        ? { ...tile, idea: { ...tile.idea, badge: 'trending' as const } }
        : tile,
    ),
    page: 0,
    hasMore: true,
    mix: 'trends_only',
    computedAt: 1_791_091_200,
    sourcesAsOf: [{ source: 'GDELT DOC', asOf: 1_791_091_200 }],
  },
  availability: {
    entityCount: 0,
    factCount: 0,
    documentCount: 0,
    offline: false,
  },
});

const offline = model({
  statusLine: {
    text: [
      {
        kind: 'text',
        text: "You're offline. Try the sample, add companies you follow, or paste figures to check.",
      },
    ],
    tone: 'calm',
  },
  notice: {
    text: "Offline: public trends will load when you're back online.",
    action: { kind: 'open', surface: { kind: 'sources' } },
    dismissKey: 'offline',
  },
  resume: null,
  ideas: {
    ideas: [
      idea(
        'sample-meridian',
        'Example Meridian Materials',
        'Materials',
        'Three annual periods and planted integrity issues are ready offline.',
        'sample',
        true,
      ),
      idea(
        'sample-horizon',
        'Example Horizon Logistics',
        'Transportation',
        'A maturity profile and related-party links are ready offline.',
        'sample',
        true,
      ),
      idea(
        'sample-cedar',
        'Example Cedar Retail',
        'Consumer',
        'A cross-source disagreement is ready offline.',
        'sample',
        true,
      ),
      {
        kind: 'add_companies',
        action: ready('add', 'Add companies you follow'),
      },
      {
        kind: 'paste_figures',
        action: ready('paste', 'Paste figures to check'),
      },
      { kind: 'create_report', action: ready('report', 'Create a report') },
    ],
    page: 0,
    hasMore: false,
    mix: 'sample',
    computedAt: 1_791_091_200,
    sourcesAsOf: [],
  },
  availability: {
    entityCount: 3,
    factCount: 62,
    documentCount: 9,
    offline: true,
  },
});

const sample = model({
  statusLine: {
    text: [
      {
        kind: 'text',
        text: 'Sample workspace: fictional data, kept apart from yours.',
      },
    ],
    tone: 'calm',
  },
  resume: null,
  ideas: { ...offline.ideas, mix: 'sample' },
  sample: { active: true, available: true },
});

const ideasOff = model({
  notice: {
    text: 'Ideas are off.',
    action: { kind: 'open', surface: { kind: 'idea_sheet', entityId: null } },
    dismissKey: 'ideas-off',
  },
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
export const ReturningWithoutNews: Story = {
  args: {
    initialStartModel: model({
      statusLine: {
        text: [
          {
            kind: 'text',
            text: 'Nothing new for your companies since yesterday.',
          },
        ],
        tone: 'calm',
      },
    }),
  },
};
export const FirstRunOnline: Story = { args: { initialStartModel: firstRun } };
export const FirstRunOffline: Story = { args: { initialStartModel: offline } };
export const LocalPortfolio: Story = {
  args: {
    initialStartModel: model({
      statusLine: {
        text: [{ kind: 'text', text: 'Your portfolio: one new finding.' }],
        tone: 'attention',
      },
    }),
  },
};
export const SampleActive: Story = { args: { initialStartModel: sample } };
export const IdeasTurnedOff: Story = { args: { initialStartModel: ideasOff } };
export const WhyThisPopover: Story = {
  args: { initialStartModel: model(), initialWhyIdeaId: 'meridian' },
};
export const MoreWaysExpanded: Story = {
  args: { initialStartModel: model(), initialMoreWaysOpen: true },
};
export const NewIdeasAvailable: Story = {
  args: { initialStartModel: model(), initialNewIdeasAvailable: true },
};
export const KeyboardNavigation: Story = {
  args: { initialStartModel: model() },
  parameters: {
    docs: {
      description: {
        story:
          'Focus an idea and use the arrow keys; press ? to open its explanation.',
      },
    },
  },
};
export const ArabicCompanyNames: Story = {
  args: {
    initialStartModel: model({
      ideas: {
        ...model().ideas,
        ideas: [
          idea(
            'arabic',
            'شركة النور للمواد',
            'المواد الأساسية',
            'نُشر التقرير السنوي لعام 2024 يوم الخميس.',
            'new_filing',
          ),
          ...returningIdeas.slice(1),
        ],
      },
    }),
  },
  decorators: [
    Story => (
      <div dir="rtl">
        <Story />
      </div>
    ),
  ],
};

// The handoff's fictional companies live only in Storybook. Production Desk
// reads the local workspace, including when the sample workspace is selected.
export const DeskWithSidebar: Story = {
  parameters: { appFrame: true },
  render: args => <ReferenceFrame {...args} />,
};

export const DeskWithSidebarDark: Story = {
  ...DeskWithSidebar,
  globals: { theme: 'dark' },
};

export const DeskLoading: Story = {
  ...DeskWithSidebar,
  args: { loading: true },
};
export const DeskUnavailable: Story = {
  ...DeskWithSidebar,
  args: { deskError: 'Workspace unavailable', onRefresh: () => undefined },
};
export const DeskNoChanges: Story = {
  ...DeskWithSidebar,
  args: {
    desk: {
      companies: [],
      changes: [],
      schedule: [],
      workflows: 0,
      claims: 0,
      publicRequests: 0,
      lastOpen: null,
    },
  },
};

export const ReviewWithEvidence: Story = {
  parameters: { appFrame: true },
  beforeEach: reviewMocks,
  render: args => <ReferenceFrame {...args} screen="Threads" />,
};
export const ReviewWithEvidenceDark: Story = {
  ...ReviewWithEvidence,
  globals: { theme: 'dark' },
};

export const ClaimsLedger: Story = {
  parameters: { appFrame: true },
  beforeEach: claimMocks,
  render: args => <ReferenceFrame {...args} screen="Claims" />,
};
export const ClaimsLedgerDark: Story = {
  ...ClaimsLedger,
  globals: { theme: 'dark' },
};

export const WatchlistSweep: Story = {
  parameters: { appFrame: true },
  beforeEach: watchlistMocks,
  render: args => <ReferenceFrame {...args} screen="Watchlist" />,
};
export const WatchlistSweepDark: Story = {
  ...WatchlistSweep,
  globals: { theme: 'dark' },
};

export const CompanyOverview: Story = {
  parameters: { appFrame: true },
  beforeEach: companyMocks,
  render: args => <ReferenceFrame {...args} screen="Company" />,
};
export const CompanyOverviewDark: Story = {
  ...CompanyOverview,
  globals: { theme: 'dark' },
};

export const CompanyFilingDiff: Story = {
  ...CompanyOverview,
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    fireEvent.click(await page.findByRole('button', { name: 'Filing diff' }));
    await page.findByRole('button', { name: '10-Q, 23 Dec, page 14' });
  },
};
export const CompanyFilingDiffDark: Story = {
  ...CompanyFilingDiff,
  globals: { theme: 'dark' },
};

export const LibraryExplore: Story = {
  parameters: { appFrame: true },
  beforeEach: libraryMocks,
  render: args => <ReferenceFrame {...args} screen="Library" />,
};
export const LibraryExploreDark: Story = {
  ...LibraryExplore,
  globals: { theme: 'dark' },
};

export const ReportMemo: Story = {
  parameters: { appFrame: true },
  beforeEach: reportMocks,
  render: args => <ReferenceFrame {...args} screen="Reports" />,
};
export const ReportMemoDark: Story = {
  ...ReportMemo,
  globals: { theme: 'dark' },
};

export const QuarterlyCheck: Story = {
  parameters: { appFrame: true },
  beforeEach: workflowMocks,
  render: args => <ReferenceFrame {...args} screen="Workflows" />,
};
export const QuarterlyCheckDark: Story = {
  ...QuarterlyCheck,
  globals: { theme: 'dark' },
};

export const GraphLanes: Story = {
  parameters: { appFrame: true },
  beforeEach: graphMocks,
  render: args => <ReferenceFrame {...args} screen="Graph" />,
};
export const GraphLanesDark: Story = {
  ...GraphLanes,
  globals: { theme: 'dark' },
};

export const ThisDevice: Story = {
  parameters: { appFrame: true },
  beforeEach: deviceMocks,
  render: args => <ReferenceFrame {...args} screen="Settings" />,
};
export const ThisDeviceDark: Story = {
  ...ThisDevice,
  globals: { theme: 'dark' },
};

export const CallPlan: Story = {
  parameters: { appFrame: true },
  beforeEach: callMocks,
  render: args => <ReferenceFrame {...args} calls="plan" />,
};
export const CallPlanDark: Story = {
  ...CallPlan,
  globals: { theme: 'dark' },
};

export const AgentConversation: Story = {
  ...CallPlan,
  render: args => <ReferenceFrame {...args} calls="active" />,
};
export const AgentConversationDark: Story = {
  ...AgentConversation,
  globals: { theme: 'dark' },
};
export const ListeningLive: Story = {
  ...CallPlan,
  render: args => <ReferenceFrame {...args} calls="listening" />,
};
export const ListeningLiveDark: Story = {
  ...ListeningLive,
  globals: { theme: 'dark' },
};

export const SavedAnswers: Story = {
  ...CallPlan,
  render: args => <ReferenceFrame {...args} calls="answers" />,
};
export const WebcastTranscript: Story = {
  ...CallPlan,
  render: args => <ReferenceFrame {...args} calls="webcast" />,
};

type Screen =
  | 'Desk'
  | 'Threads'
  | 'Claims'
  | 'Company'
  | 'Watchlist'
  | 'Library'
  | 'Workflows'
  | 'Graph'
  | 'Reports'
  | 'Settings';
function ReferenceFrame({
  screen = 'Desk',
  calls,
  ...args
}: ComponentProps<typeof StartScreen> & {
  screen?: Screen;
  calls?: CallFrame;
}) {
  const review = screen === 'Threads';
  const [saved, save] = useState(false);
  const sidebarLayout = useSidebarLayout(saved, save);
  const now = Math.floor(Date.now() / 1000);
  const time = (day: number, hour: number, minute: number) => {
    const date = new Date();
    date.setDate(date.getDate() + day);
    return date.setHours(hour, minute, 0, 0) / 1000;
  };
  const names = [
    ['HFS', 'Halden Freight Systems'],
    ['CRVN', 'Corvane Semiconductor'],
    ['MRDA', 'Meridia Health'],
    ['KSTL', 'Kestrel Payments'],
    ['TSLE', 'Tessel Energy'],
    ['BWU', 'Brightwater Utilities'],
  ];
  const companies = names.map(([symbol, name], index) => ({
    id: symbol,
    symbol,
    name,
    changes: [2, 1, 1, 0, 0, 0][index],
    review: index === 3,
    latest: now - index * 3600,
  }));
  const changes: DeskData['changes'] = [
    {
      kind: 'document',
      title: names[0][1],
      symbol: 'HFS',
      status: 'Disputed',
      at: time(0, 2, 14),
      detail:
        'Q3 10-Q filed. The call said margin grew on pricing. Note 4 shows a depreciation change did most of it.',
    },
    {
      kind: 'finding',
      title: names[1][1],
      symbol: 'CRVN',
      status: 'High flag',
      at: time(0, 1, 50),
      detail:
        'Auditor changed in an 8-K, two weeks before year end. No reason given in the filing.',
    },
    {
      kind: 'document',
      title: names[2][1],
      symbol: 'MRDA',
      status: 'Unexplained',
      at: time(-1, 17, 30),
      detail:
        'Annual report restates FY2025 equity by −$184.7M with no charge to profit.',
    },
    {
      kind: 'finding',
      title: names[3][1],
      symbol: 'KSTL',
      status: 'Review',
      at: time(-1, 16, 30),
      detail:
        'A second-tier subsidiary matches a sanctions list entry by name only. Needs your review.',
    },
    {
      kind: 'run',
      title: 'Weekly watchlist sweep',
      symbol: 'RUN',
      status: 'Done',
      at: time(-1, 9, 40),
      detail:
        'Finished overnight. 12 companies, 3 new findings, 41 public requests, 0 failures.',
    },
    {
      kind: 'call',
      title: 'Call to Halden investor relations',
      symbol: 'CALL',
      status: 'Answered',
      at: time(-2, 15, 30),
      detail:
        '4 of 5 questions answered. Transcript and recording are saved to the thread.',
    },
  ].map((item, index) => ({
    ...item,
    kind: item.kind as DeskData['changes'][number]['kind'],
    companyId: companies[index]?.id ?? null,
    threadId: null,
    id: String(index),
  }));
  const data: DeskData = {
    companies,
    changes,
    workflows: 3,
    claims: 7,
    publicRequests: 12,
    lastOpen: now - 16 * 3600,
    pendingCalls: 2,
    schedule: [
      {
        threadId: 'sweep',
        title: 'Weekly watchlist sweep',
        at: time(0, 22, 0),
      },
      { threadId: 'brief', title: 'Morning brief', at: time(1, 6, 30) },
    ],
  };
  const threads: ThreadSummary[] = [
    'Halden Freight: margin claim',
    'Weekly watchlist sweep',
    'Corvane Q3 call, live notes',
    'Meridia annual report diff',
    'FX exposure, euro holdings',
    'Kestrel related parties',
  ].map((title, i) => ({
    id: String(i),
    title,
    scope: '',
    period: null,
    pinned: i < 2,
    kind: (
      [
        'review',
        'surveillance',
        'surveillance',
        'review',
        'terminal',
        'view',
      ] as const
    )[i],
    updated_at: new Date(
      (now - [120, 4320, 18, 180, 2880, 4320][i] * 60) * 1000,
    ).toISOString(),
  }));
  const initial = model();
  initial.ideas.ideas = [
    idea(
      'tsle',
      'Tessel Energy',
      'Energy',
      'News volume is four times its usual level this week while its filings are silent.',
      'trending',
    ),
    idea(
      'bwu',
      'Brightwater Utilities',
      'Utilities',
      'Receivables grew faster than revenue for three quarters in a row.',
      'flag',
    ),
  ];
  initial.ideas.hasMore = false;
  initial.ideas.ideas.forEach((tile, i) => {
    if (tile.kind === 'idea')
      tile.idea.why[0].source = i
        ? 'SEC XBRL · Local check'
        : 'GDELT · Wikimedia';
  });
  const idle = () => {};
  const snapshot =
    args.loading || args.deskError ? undefined : (args.desk ?? data);
  const showThreads = !args.loading && !args.desk;
  const deskMeta = snapshot
    ? snapshot.lastOpen
      ? 'Thu 24 Dec · Last opened 16h ago'
      : 'Thu 24 Dec · First visit'
    : 'Thu 24 Dec';
  if (args.desk) initial.ideas.ideas = [];
  return (
    <div className="app-shell">
      <Sidebar
        page={calls ? 'Calls' : screen === 'Company' ? 'Watchlist' : screen}
        {...sidebarLayout}
        data={snapshot}
        threads={showThreads ? threads : []}
        selected={review ? threads[0].id : null}
        running={showThreads ? 3 : 0}
        health="Ready"
        inference={args.inference}
        onFind={idle}
        onNavigate={idle}
        onSelect={idle}
        onNew={idle}
        onModel={args.onOpenModel}
        onSources={args.onOpenSources}
        onPin={async () => {}}
        onDelete={async () => {}}
      />
      <main className="main-surface">
        {screen === 'Workflows' ? (
          <WorkflowFixture />
        ) : screen === 'Graph' ? (
          <GraphFixture />
        ) : screen === 'Reports' ? (
          <ReportFixture />
        ) : screen === 'Company' ? (
          <CompanyFixture />
        ) : screen === 'Claims' ? (
          <ClaimsFixture />
        ) : screen === 'Watchlist' ? (
          <WatchlistFixture />
        ) : screen === 'Library' ? (
          <LibraryFixture />
        ) : screen === 'Settings' ? (
          <DeviceSettings
            notices={0}
            onActivity={idle}
            sample={false}
            inference={args.inference}
            showModel={idle}
            showSetup={idle}
            showIdeas={idle}
            onRefresh={idle}
            onSources={idle}
          />
        ) : calls ? (
          <CallsFixture frame={calls} data={data} />
        ) : review ? (
          <ReviewFixture thread={threads[0]} />
        ) : (
          <>
            <TopBar
              title="Desk"
              meta={deskMeta}
              notices={0}
              onActivity={idle}
            />
            <StartScreen
              {...args}
              desk={snapshot}
              initialStartModel={args.loading ? undefined : initial}
            />
          </>
        )}
      </main>
    </div>
  );
}
