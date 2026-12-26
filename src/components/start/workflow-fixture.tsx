// Frame 08. Rehearsal operates on fictional rows. Saving and execution
// stay disabled in the example, even if the draft is edited.
import { Builder } from '@/modules/workflows/builder';
import {
  example,
  permissions,
  type Draft,
  type Verb,
  type Listing,
  type Result,
} from '@/modules/workflows/model';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

const seed = { text: example };
const steps: [Verb, string][] = [
  ['when', 'a watchlist company files a 10-Q or 10-K'],
  [
    'read',
    'the filing and the latest call transcript, and list every claim with a number',
  ],
  ['test', 'each claim against the filed figures'],
  ['call', 'investor relations about what the files do not say'],
  ['draft', 'a memo update and a claims table'],
  ['tell', 'me on the Desk and wait for my review'],
];
const draft: Draft = {
  title: 'Quarterly claim check',
  text: example,
  steps: steps.map(([verb, sentence]) => ({
    verb,
    sentence,
    permission: permissions[verb],
    params: {
      assumed: ['when', 'call'].includes(verb),
      edited: false,
      each: ['read', 'test'].includes(verb),
      ifMissing: verb === 'call',
    },
  })),
  trigger: 'filing',
  hour: 6,
  interval: 86400,
  at: null,
  forms: ['10-Q', '10-K'],
  output: 'a memo update and a claims table',
  playbook: null,
  entityId: null,
  questions: [
    'When was the useful-life change approved?',
    'Does it also cover trailers?',
    'How many depots are operating today?',
    'Will the Q4 filing show the effect separately?',
  ],
};
const listing: Listing = {
  items: [],
  runs: [],
  periods: ['Q3 FY26', 'Q2 FY26'],
  templates: [],
  companies: [{ id: 'HFS', name: 'Halden Freight Systems' }],
  concepts: [],
  publicPeriods: [],
  sweeps: [],
  covenantSeries: [],
};
export function workflowMocks() {
  const unavailable = () => {
    throw new Error('This example cannot save, schedule or run a workflow.');
  };
  setTauriMockHandlers({
    workflow_list: () => listing,
    workflow_draft: args => {
      if ((args as { text: string }).text !== example)
        throw new Error('Only the quarterly claim check is available here.');
      return draft;
    },
    workflow_rehearse: args => {
      const { draft, period } = args as { draft: Draft; period: string };
      return {
        title: draft.title,
        period,
        status: 'simulated',
        memo: 'Example only. No requests or changes were made.',
        questions: draft.questions,
        steps: draft.steps.map(step => ({
          verb: step.verb,
          status: 'simulated',
          result: step.sentence,
        })),
        answers: [],
        differences: [],
        gaps: [],
      } satisfies Result;
    },
    workflow_save: unavailable,
    workflow_run: unavailable,
  });
  return () => setTauriMockHandlers({});
}
export function WorkflowFixture() {
  return (
    <Builder
      seed={seed}
      openCall={() => {}}
      onMatch={() => {}}
      localModel={false}
      openDocument={() => {}}
      notices={0}
      onActivity={() => {}}
      onRefresh={() => {}}
      onPlan={async () => {
        throw new Error('Calls are disabled in this example.');
      }}
    />
  );
}
