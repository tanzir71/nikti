// Fictional, local review data. The stories never start an audio source.
import { useState } from 'react';
import { AgentSession, type AgentAction } from '@/modules/calls/agent-session';
import { TranscriptSession } from '@/modules/calls/transcript-session';
import { TopBar } from '@/app/top-bar';
import { Pause, Play, Square } from 'lucide-react';
import { Button, Dialog, VerdictChip } from '@/ui';
import { Calls } from '@/modules/calls/calls';
import {
  emptyPlan,
  makeQuestion,
  type Call,
  type Inbox,
  type Turn,
} from '@/modules/calls/model';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import type { DeskData } from '@/modules/desk/data';

export type CallFrame = 'plan' | 'answers' | 'webcast' | 'active' | 'listening';
const questions = [
  [
    'When was the change to tractor useful lives approved?',
    'A date',
    'Margin thread, gap card',
  ],
  [
    'Does the change also cover trailers?',
    'Yes or no',
    'Margin thread, gap card',
  ],
  ['How many depots are operating today?', 'A number', 'Claim, 14 depots'],
  [
    'Will the Q4 filing show the effect separately?',
    'Yes or no',
    'Added by you',
  ],
].map(([text, expected, origin]) => ({
  ...makeQuestion(text),
  expected,
  origin,
}));
const plan = {
  ...emptyPlan,
  title: 'Halden investor relations',
  number: '+1 312 555 0142',
  callback: '+1 312 555 0128',
  source: 'main line from the 10-K cover page',
  jurisdiction: 'US',
  destinationZone: 'America/Chicago',
  company: 'HFS',
  questions,
};
const draft: Call = {
  id: 'plan',
  kind: 'agent',
  status: 'planned',
  plan,
  opening:
    'Hello, this is an automated assistant calling for an independent analyst. You can call back on +1 312 555 0128. I’d like to record and transcribe this call. Is that all right with you?',
  start: null,
  end: null,
  scheduled: null,
  recording: false,
  hasAudio: false,
  turns: 0,
  answered: 0,
  claims: 0,
  consent: null,
  hash: null,
};
function turn(
  at: number,
  speaker: string,
  text: string,
  claim: Turn['claim'] = null,
): Turn {
  return {
    id: String(at),
    from: at * 1000,
    to: (at + 3) * 1000,
    speaker,
    text,
    claim,
    marker: null,
    question: null,
  };
}
function answer(at: number, index: number, text: string): Turn {
  return {
    ...turn(at, 'IR', text, {
      status: 'unverified',
      detail: 'From a person, not a filing',
      questionIndex: index,
    }),
    marker: 'Answer captured',
    question: questions[index].text,
  };
}
const notes: Turn[] = [
  turn(14, 'You', questions[0].text),
  answer(21, 0, 'The board approved it in June, effective the first of July.'),
  turn(36, 'You', questions[1].text),
  answer(41, 1, 'No. Trailers stay at twelve years.'),
  {
    ...turn(
      63,
      'You',
      'I can’t take anything that has not been made public, so I will leave that out.',
    ),
    marker: 'Declined · possible inside information',
  },
  turn(72, 'You', questions[2].text),
  turn(76, 'IR', 'I’ll check the published list of sites.'),
];
const webcast: Turn[] = [
  turn(
    1082,
    'M. Okafor',
    'Demand held up across both segments. Order backlog grew 18% year on year.',
    { status: 'supported', detail: '10-K backlog table shows 17.9%.' },
  ),
  turn(1180, 'L. Brandt', 'Inventory is in line with demand.', {
    status: 'disputed',
    detail: 'Inventory is up 31% while revenue is up 9%.',
  }),
  turn(
    1231,
    'L. Brandt',
    'For the full year we guide gross margin to between 41 and 42 percent.',
    {
      status: 'tracked',
      detail: 'Forecast. Check again when a filing arrives.',
    },
  ),
  turn(
    1266,
    'M. Okafor',
    'There is no change in our relationship with our auditor.',
    {
      status: 'contradicted',
      detail: 'An 8-K on 22 December reports the auditor was dismissed.',
    },
  ),
  turn(1274, 'Operator', 'We are opening the line for questions.'),
];
const at = Date.parse('2026-12-23T14:00:00Z') / 1000;
const inbox: Inbox = {
  calls: [
    draft,
    {
      ...draft,
      id: 'registrar',
      plan: {
        ...emptyPlan,
        title: 'DMCC registrar',
        questions: [
          'What is the registered company name?',
          'When was the register last updated?',
        ].map(text => ({ ...makeQuestion(text), origin: 'Graph' })),
      },
    },
    {
      ...draft,
      id: 'scheduled',
      kind: 'listen',
      plan: { ...emptyPlan, title: 'Corvane Q4 webcast' },
      scheduled: at + 86400,
    },
    {
      ...draft,
      id: 'answers',
      kind: 'copilot',
      status: 'ended',
      start: at,
      end: at + 221,
      consent: at,
      turns: notes.length,
      answered: 2,
      claims: 2,
    },
    {
      ...draft,
      id: 'webcast',
      kind: 'listen',
      plan: { ...emptyPlan, title: 'Corvane Q4 earnings webcast' },
      status: 'ended',
      start: at - 86400,
      end: at - 86400 + 1280,
      turns: webcast.length,
      claims: 4,
    },
  ],
  questions: [],
  voice: false,
  engine: false,
  notice: false,
  rules: [{ jurisdiction: 'US', verified: false, startHour: 9, endHour: 17 }],
};
export function callMocks() {
  setTauriMockHandlers({
    call_list: () => inbox,
    call_transcript: args =>
      (args as { id: string }).id === 'webcast' ? webcast : notes,
    call_delete: () => 'cancelled',
    call_plan: () => {
      throw new Error('This example is read-only.');
    },
  });
  return () => setTauriMockHandlers({});
}
export function CallsFixture({
  frame,
  data,
}: {
  frame: CallFrame;
  data: DeskData;
}) {
  if (frame === 'active') return <LiveCallFixture />;
  if (frame === 'listening') return <ListeningFixture />;
  return (
    <Calls
      initial={frame}
      notices={0}
      data={data}
      model="qwen3.5-9b"
      onActivity={() => {}}
      onRefresh={() => {}}
    />
  );
}

// Fixed snapshots for layout work. The controls only update this component.
// There is no media stream, clipboard access, dialing or Tauri invocation.
const levels = [
  3, 8, 4, 12, 6, 16, 7, 10, 3, 5, 9, 15, 9, 6, 4, 10, 13, 7, 2, 5, 8, 10, 6, 3,
  7, 11, 5, 4, 8, 3,
].map(n => n / 180);
const liveTurns: Turn[] = [
  turn(2, 'Agent', draft.opening),
  { ...turn(9, 'IR', 'Sure, go ahead.'), marker: 'Consent recorded at 00:09' },
  turn(14, 'Agent', 'Thank you. ' + questions[0].text),
  notes[1],
  turn(36, 'Agent', questions[1].text),
  notes[3],
  {
    ...turn(178, 'IR', 'Private statement omitted.'),
    marker: 'Declined · possible inside information',
  },
  turn(
    185,
    'Agent',
    'I can’t take anything that has not been made public, so I will leave that out. ' +
      questions[2].text,
  ),
];
function LiveCallFixture() {
  const [muted, mute] = useState(false);
  const [takenOver, take] = useState(false);
  const [ended, hang] = useState(false);
  const [turns, update] = useState(liveTurns);
  const [message, show] = useState('');
  async function act(action: AgentAction) {
    switch (action.kind) {
      case 'mute':
        mute(action.muted);
        break;
      case 'take_over':
        take(true);
        break;
      case 'hang_up':
        hang(true);
        break;
      case 'tone':
        show('Sample keypad only. No tone was sent.');
        break;
      case 'line':
        update(items => [
          ...items,
          turn(222 + items.length, 'Agent', action.text),
        ]);
        break;
    }
  }
  return (
    <>
      <AgentSession
        call={{
          ...draft,
          kind: 'agent',
          consent: at + 9,
          recording: !ended,
          status: ended ? 'ended' : 'questions',
        }}
        turns={turns}
        muted={muted}
        takenOver={takenOver}
        elapsed={222000}
        levels={levels}
        notices={0}
        asking={takenOver ? undefined : 2}
        speaking="IR"
        timing={{ hearing: 0.3, thinking: 0.4, speaking: 0.2 }}
        onAction={act}
        onActivity={() => {}}
      />
      {message && (
        <Dialog title="Keypad example" onClose={() => show('')}>
          <p>{message}</p>
        </Dialog>
      )}
    </>
  );
}
const listeningTurns = webcast.slice(0, 4).map((t, i) => {
  const statements = [
    'Order backlog grew 18% year on year',
    'Inventory is in line with demand',
    'gross margin to between 41 and 42 percent',
    'no change in our relationship with our auditor',
  ];
  const text = [
    'Demand held up across both segments. Order backlog grew 18% year on year, and we enter the new year with the strongest book we have had.',
    'Inventory is in line with demand. We built ahead of two product launches, and we expect it to normalize by the second quarter.',
    t.text,
    'On the audit side there is no change in our relationship with our auditor, and we don’t expect one.',
  ][i];
  return {
    ...t,
    text,
    claim: t.claim ? { ...t.claim, statement: statements[i] } : null,
  };
});
function ListeningFixture() {
  const [paused, pause] = useState(false);
  const [ended, stop] = useState(false);
  const [question, show] = useState('');
  const call = {
    ...draft,
    kind: 'listen' as const,
    plan: { ...emptyPlan, title: 'Corvane Q4 earnings webcast' },
    status: ended ? 'ended' : 'questions',
  };
  return (
    <div className="call-fullscreen">
      <TopBar
        title={call.plan.title}
        meta="System audio · no bot joins"
        notices={0}
        onActivity={() => {}}
        status={
          <VerdictChip tone={paused || ended ? 'unverified' : 'live'}>
            {ended ? 'Ended' : paused ? 'Paused' : 'Listening'} 21:14
          </VerdictChip>
        }
      >
        {!ended && (
          <>
            <Button onClick={() => pause(!paused)}>
              {paused ? <Play /> : <Pause />}
              {paused ? 'Resume' : 'Pause'}
            </Button>
            <Button variant="primary" onClick={() => stop(true)}>
              <Square />
              Stop and save
            </Button>
          </>
        )}
      </TopBar>
      <TranscriptSession
        call={call}
        turns={listeningTurns}
        running={!ended}
        paused={paused}
        record
        busy={false}
        levels={levels}
        stamp="21:14"
        speaking="Operator is opening the line for questions"
        roles={{
          'M. Okafor': 'Chief executive',
          'L. Brandt': 'Chief financial officer',
        }}
        copy={show}
      />
      {question && (
        <Dialog title="Example question" onClose={() => show('')}>
          <p>{question}</p>
        </Dialog>
      )}
    </div>
  );
}
