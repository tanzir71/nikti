import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import {
  AudioLines,
  CalendarClock,
  Clock,
  Lock,
  Mic,
  Phone,
  PhoneOutgoing,
  Pencil,
  Plus,
  Radio,
  ShieldCheck,
  Settings2,
  Trash2,
  X,
} from 'lucide-react';
import { Button, Dialog, EmptyState, IconButton, Tag, VerdictChip } from '@/ui';
import { TopBar } from '@/app/top-bar';
import { PRODUCT_NAME } from '@/brand';
import type { DeskData } from '@/modules/desk/data';
import {
  emptyPlan,
  makeQuestion,
  type Call,
  type Inbox,
  type Mode,
  type Plan,
} from './model';
import { Live } from './live';
import { OpeningPreview } from './opening-preview';
import {
  DestinationTime,
  localInput,
  reminderTime,
  ZonePicker,
} from './destination-time';

type Props = {
  initial?: string;
  draft?: boolean;
  company?: string;
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  onSettings?: (tab: 'Voice' | 'Calls') => void;
  data?: DeskData;
  model: string | null;
};
type Editor = {
  kind: Mode;
  plan: Plan;
  schedule?: boolean;
  existing?: string;
  at?: number | null;
};
function callDetail(call: Call) {
  const questions = call.plan.questions.length;
  if (!call.end) {
    if (call.kind === 'listen') return 'Listen only · no line needed';
    if (!questions)
      return call.kind === 'copilot'
        ? 'Your own call · take notes'
        : 'No questions yet';
    return (
      questions +
      (questions === 1 ? ' question · ' : ' questions · ') +
      call.plan.questions[0].origin
    );
  }
  const elapsed = Math.max(0, call.end - (call.start ?? call.end));
  const duration =
    Math.floor(elapsed / 60) +
    'm' +
    (elapsed % 60 ? ' ' + (elapsed % 60) + 's' : '');
  const summary =
    call.kind === 'listen'
      ? call.claims + (call.claims === 1 ? ' claim caught' : ' claims caught')
      : questions
        ? call.answered + ' of ' + questions + ' answered'
        : call.turns + (call.turns === 1 ? ' entry' : ' entries');
  return summary + ' · ' + duration;
}

function callTime(call: Call) {
  const timestamp = call.end ?? call.scheduled;
  if (!timestamp) return null;
  const date = new Date(timestamp * 1000);
  return (
    <time dateTime={date.toISOString()} title={date.toLocaleString()}>
      {call.end
        ? date.toLocaleDateString('en-GB', { month: 'short', day: 'numeric' })
        : date.toLocaleString('en-GB', {
            weekday: 'short',
            hour: '2-digit',
            minute: '2-digit',
          })}
    </time>
  );
}

export function Calls({
  initial = '',
  draft = false,
  company,
  notices,
  onActivity,
  onRefresh,
  onSettings,
  data,
  model,
}: Props) {
  const [inbox, set] = useState<Inbox>();
  const [id, select] = useState(initial);
  const [editor, edit] = useState<Editor | undefined>(() =>
    draft
      ? { kind: 'agent', plan: { ...emptyPlan, company: company ?? null } }
      : undefined,
  );
  const [live, enter] = useState('');
  const [openSaved, setOpenSaved] = useState(Boolean(initial));
  const [error, fail] = useState('');
  const [busy, wait] = useState(false);
  const [revision, refresh] = useState(0);
  useEffect(() => {
    let active = true;
    void invoke<Inbox>('call_list')
      .then(data => {
        if (active) set(data);
      })
      .catch(e => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [revision]);
  const calls = inbox?.calls ?? [];
  const lastAgent = calls.reduce<Call | undefined>(
    (last, call) =>
      call.kind === 'agent' && call.end && call.end > (last?.end ?? 0)
        ? call
        : last,
    undefined,
  );
  const reply = lastAgent?.timing;
  const pending = calls.filter(c => c.status !== 'ended' && !c.scheduled);
  const current = calls.find(c => c.id === id) ?? pending[0] ?? calls[0];
  const selected = calls.find(
    c =>
      c.id === live || (openSaved && c.id === initial && c.status === 'ended'),
  );
  const byThread = new Map<string, Plan>();
  for (const { threadId, ...question } of inbox?.questions ?? []) {
    const group: Plan = byThread.get(threadId) ?? {
      ...emptyPlan,
      title: question.origin || 'Open questions',
      threadId,
      questions: [],
    };
    group.questions.push(question);
    byThread.set(threadId, group);
  }
  const questionPlans = [...byThread.values()];
  const questionPlan = questionPlans[0] ?? {
    ...emptyPlan,
    title: 'Open questions',
  };
  const create = (kind: Mode, plan: Plan = emptyPlan, schedule = false) => {
    edit({ kind, plan, schedule });
    fail('');
  };
  function revise(kind: Mode, schedule = false) {
    if (current?.status !== 'planned') {
      create(kind, current?.plan ?? questionPlan, schedule);
      return;
    }
    edit({
      kind,
      plan: current.plan,
      schedule,
      existing: current.id,
      at: current.scheduled,
    });
    fail('');
  }
  const preview = current?.plan ?? questionPlan;
  const agent = !current || current.kind === 'agent';
  const webcast = current?.kind === 'listen';
  const rule = inbox?.rules.find(r => r.jurisdiction === preview.jurisdiction);
  if (selected && inbox)
    return (
      <Live
        call={selected}
        notices={notices}
        onActivity={onActivity}
        voice={inbox.voice}
        windowsLoopback={inbox.windowsLoopback}
        screenOnDevice={inbox.screenOnDevice}
        notice={inbox.notice}
        close={() => {
          enter('');
          setOpenSaved(false);
          refresh(n => n + 1);
          onRefresh();
        }}
      />
    );
  function group(title: string, list: Call[]) {
    if (!list.length) return null;
    return (
      <>
        <h2 className="type-mono-meta">{title}</h2>
        {list.map(c => (
          <button
            key={c.id}
            aria-current={c.id === current?.id ? 'page' : undefined}
            onClick={() => select(c.id)}
          >
            {c.kind === 'listen' ? (
              <AudioLines />
            ) : c.kind === 'copilot' ? (
              <Mic />
            ) : (
              <PhoneOutgoing />
            )}
            <div>
              <strong title={c.plan.title}>{c.plan.title}</strong>
              <small>{callDetail(c)}</small>
            </div>
            {callTime(c)}
          </button>
        ))}
      </>
    );
  }
  async function removeCall(callId: string, retry = false) {
    if (busy) return;
    wait(true);
    fail('');
    try {
      const result = await invoke<'cancelled' | 'deleted' | 'pending'>(
        'call_delete',
        {
          id: callId,
          retry,
        },
      );
      if (result === 'cancelled') return;
      set(previous => {
        if (!previous) return previous;
        const pendingDeletes = (previous.pendingDeletes ?? []).filter(
          item => item !== callId,
        );
        if (result === 'pending') pendingDeletes.push(callId);
        return {
          ...previous,
          calls: previous.calls.filter(call => call.id !== callId),
          pendingDeletes,
        };
      });
      select(selectedId => (selectedId === callId ? '' : selectedId));
      refresh(n => n + 1);
      onRefresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  async function save(plan: Plan, scheduled: number | null) {
    if (!editor) return;
    wait(true);
    fail('');
    try {
      const callId = await invoke<string>('call_plan', {
        plan,
        kind: editor.kind,
        scheduled,
        existing: editor.existing ?? null,
      });
      select(callId);
      if (editor.kind !== 'agent' && !scheduled) enter(callId);
      edit(undefined);
      refresh(n => n + 1);
      onRefresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <TopBar
        title="Calls"
        meta={
          pending.length
            ? pending.every(c => c.kind === 'agent' && !c.blocked)
              ? pending.length +
                (pending.length === 1
                  ? ' waits for your approval'
                  : ' wait for your approval')
              : pending.length + ' waiting for you'
            : 'Plans and transcripts'
        }
        onActivity={onActivity}
        notices={notices}
      >
        <Button onClick={() => create('listen')}>
          <AudioLines />
          Listen to a webcast
        </Button>
        <Button variant="primary" onClick={() => create('agent')}>
          <Plus />
          Plan a call
        </Button>
      </TopBar>
      {error && !editor && <p role="alert">{error}</p>}
      {inbox?.pendingDeletes?.length ? (
        <div className="call-cleanups" role="status">
          {inbox.pendingDeletes.map(callId => (
            <div key={callId} className="call-cleanup">
              <span>
                Files from deleted call{' '}
                <code title={callId}>{callId.slice(0, 8)}</code> may still be on
                this device. Close any player or editor that has them open.
              </span>
              <Button
                disabled={busy}
                aria-label={'Retry removal for call ' + callId.slice(0, 8)}
                onClick={event => {
                  if (event.isTrusted) void removeCall(callId, true);
                }}
              >
                Retry removal
              </Button>
            </div>
          ))}
        </div>
      ) : null}
      <div className="calls-layout">
        <nav aria-label="Calls">
          {group('Waiting for you', pending)}
          {questionPlans.length > 0 && (
            <h2 className="type-mono-meta">Open questions</h2>
          )}
          {questionPlans.map(plan => (
            <button key={plan.threadId} onClick={() => create('agent', plan)}>
              <PhoneOutgoing />
              <div>
                <strong title={plan.title}>{plan.title}</strong>
                <small>
                  {plan.questions.length}{' '}
                  {plan.questions.length === 1 ? 'question' : 'questions'} ·
                  Plan a call
                </small>
              </div>
            </button>
          ))}
          {group(
            'Scheduled',
            calls.filter(c => !!c.scheduled && !c.end),
          )}
          {group(
            'Done',
            calls.filter(c => c.status === 'ended'),
          )}
        </nav>
        {!current && !preview.questions.length ? (
          <section className="calls-empty">
            <EmptyState
              title="Listen to a webcast"
              detail="Follow a webcast in real time and check figures against filings."
              action={
                <Button variant="primary" onClick={() => create('listen')}>
                  Listen to a webcast
                </Button>
              }
            />
            <EmptyState
              title="Take notes on my call"
              detail="Use your usual calling app and match answers to your questions."
              action={
                <Button onClick={() => create('copilot')}>Take notes</Button>
              }
            />
            <EmptyState
              title="Plan an agent call"
              detail="Prepare public questions for a call on your own phone line."
              action={
                <Button onClick={() => create('agent')}>Plan a call</Button>
              }
            />
          </section>
        ) : (
          <section className="call-plan">
            <header>
              <h1>{preview.title}</h1>
              <VerdictChip
                tone={
                  current?.end
                    ? 'supported'
                    : agent && current?.blocked
                      ? 'unverified'
                      : 'accent'
                }
              >
                {current?.end
                  ? 'Saved'
                  : agent && current?.blocked
                    ? 'Do not call'
                    : current?.scheduled
                      ? 'Scheduled'
                      : agent
                        ? 'Needs your approval'
                        : 'Ready'}
              </VerdictChip>
              {current &&
                (current.status === 'ended' ||
                  current.status === 'planned') && (
                  <div className="call-actions">
                    {current.kind === 'agent' &&
                      current.status === 'planned' && (
                        <IconButton
                          label="Edit call plan"
                          disabled={busy}
                          onClick={() => revise('agent')}
                        >
                          <Pencil />
                        </IconButton>
                      )}
                    <IconButton
                      className="call-delete"
                      label={
                        current.end ? 'Delete saved call' : 'Delete call plan'
                      }
                      disabled={busy}
                      onClick={event => {
                        if (event.isTrusted) void removeCall(current.id);
                      }}
                    >
                      <Trash2 />
                    </IconButton>
                  </div>
                )}
            </header>
            <code>
              {agent ? (
                <>
                  {preview.number || 'Number needed'} ·{' '}
                  {preview.source || 'No source yet'} ·{' '}
                  <DestinationTime
                    zone={preview.destinationZone}
                    timestamp={current?.start ?? current?.scheduled}
                    fallback={preview.jurisdiction}
                  />
                </>
              ) : (
                [
                  webcast ? 'Webcast' : 'Your own call',
                  current?.end
                    ? new Date(current.end * 1000).toLocaleString()
                    : inbox?.voice
                      ? 'Local transcription'
                      : 'Typed notes',
                ].join(' · ')
              )}
            </code>
            {agent ? (
              <section className="call-opening">
                <header>
                  <h2>The first thing it says</h2>
                  <small>
                    <Lock />
                    Always said. Cannot be removed.
                  </small>
                </header>
                <p>
                  “
                  {current?.opening ??
                    'Add the recipient and your callback number to complete the disclosure.'}
                  ”
                </p>
                {current &&
                  current.status === 'planned' &&
                  !editor &&
                  inbox?.speaking &&
                  inbox.speaking.count > 0 && (
                    <OpeningPreview
                      key={current.id + current.opening + inbox.speaking.index}
                      call={current}
                      profile={inbox.speaking}
                      refresh={() => refresh(n => n + 1)}
                    />
                  )}
              </section>
            ) : (
              <section className="call-opening">
                <header>
                  <h2>
                    {current?.end
                      ? 'Session summary'
                      : webcast
                        ? 'Before you listen'
                        : 'Before you start'}
                  </h2>
                </header>
                <p>
                  {current?.end
                    ? current.turns +
                      ' transcript entries · ' +
                      (current.recovered
                        ? 'Recovered after interruption'
                        : 'Saved on this device')
                    : webcast
                      ? 'Only record material you have the right to record. No bot joins the meeting.'
                      : 'Call using your usual phone or meeting app. Ask everyone for permission before you start recording.'}
                </p>
              </section>
            )}
            <header>
              <h2>Questions</h2>
              <Tag>{preview.questions.length}</Tag>
              {!webcast && !current?.end && (
                <button
                  className="text-action"
                  onClick={() => revise(current?.kind ?? 'agent')}
                >
                  Add a question
                </button>
              )}
            </header>
            <ol>
              {preview.questions.map((q, i) => (
                <li key={i}>
                  <code>{i + 1}</code>
                  <span title={q.text}>{q.text}</span>
                  <Tag outline>{q.expected}</Tag>
                  <small title={q.origin}>{q.origin}</small>
                </li>
              ))}
            </ol>
            {agent && (
              <>
                <h2>Rules for this call</h2>
                <div className="call-rules">
                  {[
                    [
                      Radio,
                      'Recording',
                      'The agent asks everyone on the line before recording. A refusal stops recording.',
                    ],
                    [
                      Clock,
                      'Hours and limits',
                      'Only ' +
                        String(rule?.startHour ?? 9).padStart(2, '0') +
                        ':00 to ' +
                        (rule?.endHour ?? 17) +
                        ':00 on business days at the destination. One attempt, no voicemail, eight minutes at most.',
                    ],
                    [
                      ShieldCheck,
                      'Inside information',
                      'It never asks for anything non-public. If some is offered, it declines and flags the moment.',
                    ],
                  ].map(([Icon, title, body]) => {
                    const Symbol = Icon as typeof Clock;
                    return (
                      <article key={String(title)}>
                        <strong>
                          <Symbol />
                          {String(title)}
                        </strong>
                        <p>{String(body)}</p>
                      </article>
                    );
                  })}
                </div>
                <small>
                  {!rule?.verified && 'Check local rules. '}This is not legal
                  advice.
                </small>
              </>
            )}
            <footer>
              {current?.end ? (
                <Button onClick={() => enter(current.id)}>
                  Open saved transcript
                </Button>
              ) : (
                <>
                  {agent && (
                    <small role="status">
                      {current?.blocked
                        ? 'This number is on the do-not-call list. You can still edit this draft.'
                        : 'You approve every call. Nothing dials on its own.'}
                    </small>
                  )}
                  {current?.kind === 'listen' || current?.kind === 'copilot' ? (
                    <Button onClick={() => enter(current.id)}>
                      Open session
                    </Button>
                  ) : (
                    <>
                      <Button
                        disabled
                        title="No SIP transport connected"
                        variant="primary"
                      >
                        <PhoneOutgoing />
                        Approve and call now
                      </Button>
                      <Button
                        disabled={current?.blocked}
                        onClick={() => revise('agent', true)}
                      >
                        <CalendarClock />
                        Schedule
                      </Button>
                      <Button variant="ghost" onClick={() => revise('copilot')}>
                        <Mic />I will call myself, take notes
                      </Button>
                    </>
                  )}
                </>
              )}
            </footer>
          </section>
        )}
        <aside className="calls-line">
          <h2>
            Line
            {onSettings && (
              <IconButton
                label="Call settings"
                onClick={() => onSettings('Calls')}
              >
                <Settings2 />
              </IconButton>
            )}
          </h2>
          <article>
            <header>
              <span className="model-dot" aria-hidden="true" />
              <strong>Your SIP line</strong>
              <small>{inbox?.line ? 'Not registered' : 'Not connected'}</small>
            </header>
            <p>
              {inbox?.line && (
                <>
                  <bdi>{inbox.line.host}</bdi> ·{' '}
                  {inbox.line.enabled ? 'Host allowed' : 'Permission off'}
                  <br />
                </>
              )}
              The phone carrier is the one outside part. {PRODUCT_NAME} has no
              line of its own.
            </p>
          </article>
          <h2>
            On this device
            {onSettings && (
              <IconButton
                label="Voice settings"
                onClick={() => onSettings('Voice')}
              >
                <Settings2 />
              </IconButton>
            )}
          </h2>
          <dl>
            <dt>Hearing</dt>
            <dd>{inbox?.voice ? 'Whisper' : 'Unavailable'}</dd>
            <dt>Turn taking</dt>
            <dd>
              {inbox?.voice
                ? inbox.speaking?.count
                  ? 'Smart Turn v3'
                  : 'Silero VAD'
                : 'Unavailable'}
            </dd>
            <dt>Thinking</dt>
            <dd>{model ?? 'No model'}</dd>
            <dt>Speaking</dt>
            <dd>
              {inbox?.speaking?.count
                ? 'Kokoro · Voice ' + (inbox.speaking.index + 1)
                : 'Unavailable'}
            </dd>
            <dt>Reply time, last call</dt>
            {reply ? (
              <dd title="Time from the end of the other speaker’s turn to the first reply frame">
                {(reply.hearing + reply.thinking + reply.speaking).toFixed(1)} s
              </dd>
            ) : (
              <dd aria-label="No measurement">—</dd>
            )}
          </dl>
          <Button disabled>
            <Phone />
            Test call to my own phone
          </Button>
          <hr />
          <h2>Other ways to connect</h2>
          <button onClick={() => create('listen')}>
            <strong>Listen only</strong>
            <small>
              {inbox?.voice
                ? 'Transcribe a webcast playing on this computer. No line.'
                : 'Take notes during a webcast. No line needed.'}
            </small>
          </button>
          <button onClick={() => create('copilot', current?.plan ?? emptyPlan)}>
            <strong>Take notes on my call</strong>
            <small>
              {inbox?.voice
                ? 'You talk. Follow the transcript and mark answers.'
                : 'Take written notes and mark answers.'}
            </small>
          </button>
          <button disabled>
            <strong>My own phone</strong>
            <small>Over Bluetooth. Experimental.</small>
          </button>
          <p>Typed notes work without a microphone or a model.</p>
        </aside>
      </div>
      {editor && (
        <PlanEditor
          initial={editor}
          inbox={inbox}
          data={data}
          busy={busy}
          error={error}
          close={() => edit(undefined)}
          save={save}
        />
      )}
    </>
  );
}

function PlanEditor({
  initial,
  inbox,
  data,
  busy,
  error,
  close,
  save,
}: {
  initial: Editor;
  inbox?: Inbox;
  data?: DeskData;
  busy: boolean;
  error: string;
  close: () => void;
  save: (p: Plan, t: number | null) => Promise<void>;
}) {
  const [plan, set] = useState(initial.plan);
  const [schedule, time] = useState(() => {
    if (!initial.at || initial.kind === 'copilot') return '';
    return localInput(new Date(initial.at * 1000));
  });
  const [text, ask] = useState('');
  // Editing a question must not move a saved reminder from the second
  // occurrence of an autumn clock change to the first.
  const original = initial.at ? new Date(initial.at * 1000) : null;
  const reminder =
    original && localInput(original) === schedule
      ? original
      : reminderTime(schedule);
  const invalidTime = Boolean(schedule && !reminder);
  const update = (changes: Partial<Plan>) => set({ ...plan, ...changes });
  const title =
    initial.kind === 'listen'
      ? 'Listen to a webcast'
      : initial.kind === 'agent'
        ? 'Plan a call'
        : 'Take notes on my call';
  return (
    <Dialog title={title} onClose={close} busy={busy}>
      <form
        className="call-editor"
        onSubmit={e => {
          e.preventDefault();
          if (invalidTime) return;
          void save(
            {
              ...plan,
              questions: text.trim()
                ? [...plan.questions, makeQuestion(text.trim())]
                : plan.questions,
            },
            reminder ? reminder.getTime() / 1000 : null,
          );
        }}
      >
        <fieldset className="call-fields" disabled={busy}>
          <label>
            {initial.kind === 'listen' ? 'Webcast' : 'Call title'}
            <input
              required
              placeholder={
                initial.kind === 'listen'
                  ? 'Who or what are you listening to?'
                  : 'Who are you calling?'
              }
              value={plan.title}
              onChange={e => update({ title: e.target.value })}
            />
          </label>
          <label>
            Company
            <select
              value={plan.company ?? ''}
              onChange={e => update({ company: e.target.value || null })}
            >
              <option value="">No company linked</option>
              {data?.companies.map(c => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </label>
          {initial.kind === 'agent' && (
            <>
              <label>
                Phone number
                <input
                  type="tel"
                  placeholder="Phone number with country code"
                  value={plan.number}
                  onChange={e => update({ number: e.target.value })}
                />
              </label>
              <label>
                Source
                <input
                  placeholder="Where the number came from"
                  value={plan.source}
                  onChange={e => update({ source: e.target.value })}
                />
              </label>
              <label>
                Callback number
                <input
                  type="tel"
                  placeholder="Your callback number"
                  value={plan.callback}
                  onChange={e => update({ callback: e.target.value })}
                />
              </label>
              <label>
                Destination
                <select
                  value={plan.jurisdiction}
                  onChange={e =>
                    update({
                      jurisdiction: e.target.value,
                      destinationZone: undefined,
                    })
                  }
                >
                  {!inbox?.rules.some(
                    r => r.jurisdiction === plan.jurisdiction,
                  ) && <option>{plan.jurisdiction}</option>}
                  {inbox?.rules.map(r => (
                    <option key={r.jurisdiction}>{r.jurisdiction}</option>
                  ))}
                </select>
              </label>
              <ZonePicker
                value={plan.destinationZone}
                change={destinationZone => update({ destinationZone })}
              />
              {(initial.schedule || initial.at != null) && (
                <div className="call-reminder">
                  <label>
                    Reminder in your time zone
                    <input
                      required={initial.at == null}
                      type="datetime-local"
                      value={schedule}
                      aria-invalid={invalidTime}
                      onChange={e => time(e.target.value)}
                    />
                  </label>
                  {invalidTime ? (
                    <p role="alert">
                      That time does not exist on the local clock. Choose
                      another time.
                    </p>
                  ) : reminder && plan.destinationZone ? (
                    <DestinationTime
                      zone={plan.destinationZone}
                      timestamp={reminder.getTime() / 1000}
                      fallback={plan.jurisdiction}
                    />
                  ) : null}
                  <p>
                    {initial.at != null && !schedule
                      ? 'Saving will remove the reminder.'
                      : 'This saves a reminder. It cannot place a call.'}
                  </p>
                </div>
              )}
            </>
          )}
        </fieldset>
        {initial.kind !== 'listen' && (
          <fieldset className="call-questions" disabled={busy}>
            <legend>
              Questions <Tag>{plan.questions.length}</Tag>
            </legend>
            {plan.threadId && (
              <p className="table-note">
                The saved transcript and answers will be linked to{' '}
                {plan.questions.find(q => q.questionId)?.origin ||
                  'the original thread'}
                .
              </p>
            )}
            {plan.questions.map((q, i) => (
              <div className="edit-question" key={i}>
                <span>
                  {q.text}
                  <small>{q.origin}</small>
                </span>
                <select
                  aria-label={'Expected answer for question ' + (i + 1)}
                  value={q.expected}
                  onChange={e =>
                    update({
                      questions: plan.questions.map((v, j) =>
                        j === i ? { ...v, expected: e.target.value } : v,
                      ),
                    })
                  }
                >
                  {['Free text', 'A date', 'A number', 'Yes or no'].map(t => (
                    <option key={t}>{t}</option>
                  ))}
                </select>
                <IconButton
                  label={'Remove question ' + (i + 1)}
                  onClick={() =>
                    update({
                      questions: plan.questions.filter((_, j) => i !== j),
                    })
                  }
                >
                  <X />
                </IconButton>
              </div>
            ))}
            <div className="call-add-question">
              <input
                aria-label="Add a question"
                placeholder="Add a question"
                value={text}
                onChange={e => ask(e.target.value)}
              />
              <Button
                disabled={!text.trim()}
                onClick={() => {
                  update({
                    questions: [...plan.questions, makeQuestion(text.trim())],
                  });
                  ask('');
                }}
              >
                <Plus /> Add question
              </Button>
            </div>
            {inbox?.questions
              .filter(
                q =>
                  (!plan.threadId || plan.threadId === q.threadId) &&
                  !plan.questions.some(
                    item => item.questionId === q.questionId,
                  ),
              )
              .map(({ threadId, ...q }) => (
                <button
                  key={q.questionId}
                  className="call-thread-question"
                  type="button"
                  onClick={() =>
                    update({
                      threadId: plan.threadId ?? threadId,
                      questions: [...plan.questions, q],
                    })
                  }
                >
                  <Plus />{' '}
                  <span>
                    {q.text}
                    <small>{q.origin}</small>
                  </span>
                </button>
              ))}
          </fieldset>
        )}
        <footer>
          {error && <p role="alert">{error}</p>}
          <Button variant="ghost" disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button
            disabled={busy || invalidTime}
            variant="primary"
            type="submit"
          >
            {initial.kind === 'agent' ? 'Save plan' : 'Continue'}
          </Button>
        </footer>
      </form>
    </Dialog>
  );
}
