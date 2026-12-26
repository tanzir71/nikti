import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import {
  ArrowUp,
  Clock,
  GitBranch,
  History,
  List,
  Play,
  Plus,
  Repeat,
} from 'lucide-react';
import { TopBar } from '@/app/top-bar';
import {
  Button,
  Dialog,
  IconButton,
  SegmentedControl,
  Tag,
  Toggle,
} from '@/ui';
import {
  example,
  icons,
  labels,
  permissions,
  preserve,
  type Draft,
  type Listing,
  type Result,
  type Saved,
  type Seed,
  type Step,
  type Verb,
} from './model';
import { Review } from './review';
import { CovenantFields } from './covenant';
import { FieldSuggestions } from './field-suggestions';

const stages = ['Describe', 'Check', 'Rehearse', 'Review'] as const;
const verbs = Object.keys(icons) as Verb[];
const date = (time: number) => new Date(time * 1000).toLocaleString();
const daily = (hour: number) => String(hour).padStart(2, '0') + ':00';
const manualStep = (verb: Verb): Step => ({
  verb,
  sentence: '',
  params: { each: false, ifMissing: false, edited: true, assumed: false },
  permission: permissions[verb],
});
type Edit = { index: number; step: Step };
type Props = {
  openCall: (id: string) => void;
  onMatch: (id: string) => void;
  localModel: boolean;
  openDocument: (id: string, page?: number, record?: string) => void;
  seed: Seed;
  notices: number;
  onActivity: () => void;
  onRefresh: () => void;
  onPlan: (q: string) => Promise<void>;
};

export function Builder({
  openCall,
  onMatch,
  localModel,
  openDocument,
  seed,
  notices,
  onActivity,
  onRefresh,
  onPlan,
}: Props) {
  const [listing, list] = useState<Listing>({
    items: [],
    runs: [],
    periods: [],
    templates: [],
    companies: [],
    concepts: [],
    publicPeriods: [],
    sweeps: [],
    covenantSeries: [],
  });
  const [draft, update] = useState<Draft>();
  const [saved, select] = useState<Saved>();
  const [stage, show] = useState<(typeof stages)[number]>('Check');
  const [text, describe] = useState(seed.text ?? example);
  const [change, modify] = useState('');
  const [editing, edit] = useState<Edit>();
  const [assumption, setAssumption] = useState<
    'trigger' | 'output' | 'questions' | 'list'
  >();
  const [active, highlight] = useState<number>();
  const [result, setResult] = useState<Result>();
  const [period, choose] = useState('');
  const [dirty, setDirty] = useState(false);
  const [busy, wait] = useState(false);
  const [error, fail] = useState('');
  const [message, notify] = useState('');
  const [question, write] = useState('');
  function open(item: Saved) {
    select(item);
    highlight(undefined);
    write('');
    update(item.draft);
    if (item.draft.playbook) choose('');
    describe(item.draft.text);
    setDirty(false);
    setResult(undefined);
    show('Check');
    setAssumption(undefined);
    fail('');
    modify('');
  }
  useEffect(() => {
    let live = true;
    void (async () => {
      const all = await invoke<Listing>('workflow_list');
      if (!live) return;
      list(all);
      choose(all.periods[1] ?? all.periods[0] ?? '');
      const saved =
        all.items.find(
          s =>
            s.id ===
            (seed.workflowId ??
              all.runs.find(r => r.id === seed.runId)?.workflow),
        ) ?? all.items[0];
      if (saved && !seed.text) open(saved);
      else {
        const first = await invoke<Draft>('workflow_draft', {
          text: seed.text ?? example,
        });
        if (!live) return;
        if (first.playbook) choose('');
        update({
          ...first,
          entityId: first.playbook ? null : (seed.entityId ?? null),
        });
      }
      if (seed.runId) {
        const review = await invoke<Result>('workflow_review', {
          runId: seed.runId,
        });
        if (live) {
          setResult(review);
          show('Review');
        }
      }
    })().catch(e => {
      if (live) {
        fail(String(e));
        show('Describe');
      }
    });
    return () => {
      live = false;
    };
  }, [seed]);
  async function run(fn: () => Promise<void>) {
    if (busy) return;
    wait(true);
    fail('');
    notify('');
    try {
      await fn();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function patch(fields: Partial<Draft>) {
    if (!draft) return;
    update({ ...draft, ...fields });
    setDirty(true);
    setResult(undefined);
    fail('');
  }
  function generate(request: string) {
    void run(async () => {
      const next = await invoke<Draft>('workflow_draft', { text: request });
      if (next.playbook !== draft?.playbook) choose('');
      highlight(undefined);
      update(preserve(next, draft));
      describe(request);
      modify('');
      show('Check');
      setResult(undefined);
      setDirty(true);
    });
  }
  async function reload() {
    const all = await invoke<Listing>('workflow_list');
    list(all);
    onRefresh();
    return all;
  }
  const enable = () =>
    void run(async () => {
      if (!draft) return;
      const id = await invoke<string>('workflow_save', {
        id: saved?.id ?? null,
        version: saved?.version ?? 0,
        draft,
      });
      const current = (await reload()).items.find(s => s.id === id);
      if (current) open(current);
      notify(
        'Version ' +
          current?.version +
          ' is on. Changes apply to the next run.',
      );
    });
  const rehearse = () =>
    void run(async () => {
      if (!draft) return;
      const data = await invoke<Result>('workflow_rehearse', {
        draft,
        period: rehearsalPeriod || null,
      });
      setResult(data);
      show('Rehearse');
    });
  const execute = () =>
    void run(async () => {
      if (!saved) return;
      const data = await invoke<Result>('workflow_run', { id: saved.id });
      setResult(data);
      show('Review');
      await reload();
    });
  const review = (runId: string) =>
    void run(async () => {
      const data = await invoke<Result>('workflow_review', { runId });
      setAssumption(undefined);
      setResult(data);
      show('Review');
    });
  const drawer = assumption === 'list';
  const checked = !!saved?.enabled && !dirty;
  const newWorkflow = () => {
    select(undefined);
    highlight(undefined);
    write('');
    update(undefined);
    setResult(undefined);
    setAssumption(undefined);
    describe('');
    modify('');
    show('Describe');
    fail('');
    notify('');
    setDirty(false);
  };
  const steps = draft?.steps ?? [];
  const callIndex = steps.findIndex(s => s.verb === 'call');
  const selectedIndex =
    active ??
    (callIndex >= 0
      ? callIndex
      : steps.findIndex(s => s.verb === 'fetch' || s.verb === 'ask'));
  const callStep = callIndex >= 0;
  const snapshots = listing.sweeps.filter(
    row => row.scope === (draft?.entityId ?? 'Watchlist'),
  );
  const snapshotDate = (id: string) => {
    const row = snapshots.find(item => item.id === id);
    return row ? date(row.at) : '';
  };
  const periods = draft?.sweep
    ? snapshots.map(row => row.id)
    : draft?.sanctions
      ? []
      : draft?.playbook
        ? listing.publicPeriods
        : listing.periods;
  const rehearsalPeriod = periods.includes(period) ? period : '';
  const watch =
    draft?.sweep ||
    !!draft?.covenant ||
    draft?.sanctions ||
    draft?.trigger === 'filing' ||
    steps.some(step => step.params.each) ||
    draft?.text.toLowerCase().includes('watchlist');
  const assumptions = draft
    ? [
        ...(draft.trigger === 'filing' && !steps[0]?.params.edited
          ? [
              {
                label: 'Which filings',
                value: draft.forms.join(' and ') + ' only',
                key: 'trigger' as const,
              },
              {
                label: 'When to look',
                value: 'Every morning at ' + daily(draft.hour),
                key: 'trigger' as const,
              },
            ]
          : []),
        ...(steps.some(s => s.verb === 'draft' && !s.params.edited)
          ? [
              {
                label: 'What to make',
                value: draft.output,
                key: 'output' as const,
              },
            ]
          : []),
      ]
    : [];
  function addStep(verb: Verb, fields: Partial<Step['params']> = {}) {
    const step = manualStep(verb);
    edit({
      index: steps.length,
      step: { ...step, params: { ...step.params, ...fields } },
    });
  }
  function applyStep(item: Edit) {
    const next = [...steps];
    const step = {
      ...item.step,
      permission: permissions[item.step.verb],
      params: { ...item.step.params, edited: true, assumed: false },
    };
    const adding = item.index === steps.length;
    const index =
      adding && steps.at(-1)?.verb === 'tell' ? steps.length - 1 : item.index;
    if (adding) next.splice(index, 0, step);
    else next[index] = step;
    highlight(index);
    patch({
      steps: next,
      ...(step.verb === 'draft' ? { output: step.sentence } : {}),
    });
    edit(undefined);
  }
  const state =
    saved && !dirty
      ? (saved.enabled ? 'On' : 'Paused') + ' · v' + saved.version
      : 'Draft';
  return (
    <>
      <TopBar
        title={draft?.title ?? 'New workflow'}
        meta={state}
        onActivity={onActivity}
        notices={notices}
      >
        <div className="workflow-stages">
          <SegmentedControl
            label="Workflow stage"
            options={stages.map(label => ({ label, value: label }))}
            value={stage}
            onChange={s => {
              if (s === 'Rehearse') {
                rehearse();
                return;
              }
              if (s === 'Review' && !result) {
                setAssumption('list');
                return;
              }
              show(s);
            }}
          />
        </div>
        <IconButton
          label="Workflows and runs"
          onClick={() => setAssumption('list')}
        >
          <List />
        </IconButton>
        <Button
          disabled={!draft || busy || stage === 'Describe'}
          onClick={rehearse}
        >
          <History />
          Rehearse
          {rehearsalPeriod && !draft?.sweep ? ' on ' + rehearsalPeriod : ''}
        </Button>
        <Button
          disabled={!draft || busy || stage === 'Describe'}
          variant="primary"
          onClick={checked ? execute : enable}
        >
          <Play />
          {checked ? 'Run now' : saved?.enabled ? 'Save version' : 'Turn on'}
        </Button>
      </TopBar>
      {(error || message) && (
        <p className="table-note" role={error ? 'alert' : 'status'}>
          {error || message}
        </p>
      )}
      {saved?.missedAt && (
        <p className="table-note">
          Missed a run on {date(saved.missedAt)}.{' '}
          <Button disabled={busy || dirty} onClick={execute}>
            Run now
          </Button>
        </p>
      )}
      {stage === 'Describe' || !draft ? (
        <div className="workflow-describe">
          <h2>What should happen, and when?</h2>
          <textarea
            aria-label="Describe the workflow"
            value={text}
            onChange={e => describe(e.target.value)}
            placeholder={example}
          />
          <Button
            variant="primary"
            disabled={busy || !text.trim()}
            onClick={() => generate(text)}
          >
            Draft steps
          </Button>
          <h3>Start from a job</h3>
          {[
            example,
            'Results note',
            'Disclosure watch',
            'Covenant test',
            'Weekly watchlist sweep',
            'Sanctions rescreen',
            ...listing.templates,
          ].map(job => (
            <Button key={job} onClick={() => describe(job)}>
              {job === example ? 'Quarterly claim check' : job}
            </Button>
          ))}
        </div>
      ) : (
        <div className="workflow-builder">
          <aside className="workflow-description">
            <button onClick={() => show('Describe')} className="workflow-quote">
              {draft.text}
            </button>
            <p>
              {checked
                ? saved?.nextAt
                  ? 'Next check · ' + date(saved.nextAt)
                  : 'Ready to run by hand.'
                : 'Drafted in ' +
                  steps.length +
                  ' steps. ' +
                  (saved?.enabled
                    ? 'The current version is still on.'
                    : 'Nothing runs until you turn it on.')}
            </p>
            {!!assumptions.length && (
              <section>
                <h3>
                  I assumed{' '}
                  {assumptions.length === 3
                    ? 'three things'
                    : assumptions.length === 2
                      ? 'two things'
                      : 'one thing'}
                </h3>
                {assumptions.map(a => (
                  <div key={a.label}>
                    <div>
                      <small>{a.label}</small>
                      <p>{a.value}</p>
                    </div>
                    <Button onClick={() => setAssumption(a.key)}>Change</Button>
                  </div>
                ))}
              </section>
            )}
            {!draft.playbook ? (
              <label className="workflow-scope workflow-company">
                Company
                <select
                  value={draft.entityId ?? ''}
                  onChange={e => patch({ entityId: e.target.value || null })}
                >
                  <option value="">
                    {watch
                      ? 'All watchlist companies'
                      : 'All indexed companies'}
                  </option>
                  {draft.entityId &&
                    !listing.companies.some(c => c.id === draft.entityId) && (
                      <option value={draft.entityId}>{draft.entityId}</option>
                    )}
                  {listing.companies.map(c => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </label>
            ) : [
                'concept_answer',
                'facet_breakdown',
                'concept_compare',
              ].includes(draft.playbook) ? (
              <label className="workflow-scope">
                Public indicator
                <select
                  value={draft.input ?? ''}
                  onChange={e => patch({ input: e.target.value || null })}
                >
                  <option value="">Choose an indicator</option>
                  {listing.concepts.map(c => (
                    <option key={c.id} value={c.id}>
                      {c.labelEn}
                    </option>
                  ))}
                </select>
              </label>
            ) : ['regulation_lookup', 'auditor_check'].includes(
                draft.playbook,
              ) ? (
              <label className="workflow-scope">
                {draft.playbook === 'regulation_lookup'
                  ? 'Regulation or provision'
                  : 'Auditor name'}
                <input
                  value={draft.input ?? ''}
                  maxLength={100}
                  onChange={e => patch({ input: e.target.value })}
                />
              </label>
            ) : (
              <small>Uses public records stored on this device.</small>
            )}
            {draft.covenant && (
              <CovenantFields
                rule={draft.covenant}
                choices={listing.covenantSeries}
                change={covenant => patch({ covenant })}
              />
            )}
            {localModel && !draft.covenant && stage === 'Check' && (
              <FieldSuggestions draft={draft} save={patch} disabled={busy} />
            )}
            {saved?.enabled && (
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() =>
                  void run(async () => {
                    await invoke('workflow_pause', { id: saved.id });
                    select({ ...saved, enabled: false });
                    await reload();
                  })
                }
              >
                Pause workflow
              </Button>
            )}
            {draft.sweep && (
              <p>
                Runs refresh enabled sources and watched files before checking
                the holdings. Rehearsals use only saved evidence.
              </p>
            )}
            {!draft.sweep && draft.trigger === 'filing' && (
              <p>
                Checks for new filings using saved evidence and linked SEC
                records when that source is enabled.
              </p>
            )}
            {draft.sanctions && (
              <>
                <Toggle
                  label="Refresh enabled lists before screening"
                  disabled={busy}
                  checked={draft.refreshLists ?? false}
                  onChange={refreshLists => patch({ refreshLists })}
                />
                <p>
                  {draft.refreshLists
                    ? 'Runs use the OFAC and UN sources enabled in Settings. A current copy is reused. Company names stay on this device.'
                    : 'Runs use only saved OFAC and UN lists.'}{' '}
                  Rehearsals always use saved lists. Review matches in Graph.
                </p>
              </>
            )}
            {stage === 'Rehearse' && !draft.sanctions && (
              <label>
                {draft.sweep ? 'Evidence snapshot' : 'Rehearsal period'}
                <select
                  value={rehearsalPeriod}
                  onChange={e => {
                    choose(e.target.value);
                    setResult(undefined);
                  }}
                >
                  <option value="">
                    {draft.sweep
                      ? 'Current saved evidence'
                      : draft.covenant
                        ? 'Latest period'
                        : 'All indexed periods'}
                  </option>
                  {periods.map(p => (
                    <option key={p} value={p}>
                      {draft.sweep ? snapshotDate(p) : p}
                    </option>
                  ))}
                </select>
                <Button disabled={busy} onClick={rehearse}>
                  Rehearse again
                </Button>
              </label>
            )}
            <form
              onSubmit={e => {
                e.preventDefault();
                if (change.trim()) generate(draft.text + ' ' + change.trim());
              }}
            >
              <input
                placeholder="Change anything, or ask why"
                aria-label="Change workflow"
                value={change}
                onChange={e => modify(e.target.value)}
              />
              <Button
                variant="primary"
                type="submit"
                aria-label="Apply change"
                disabled={busy || !change.trim()}
              >
                <ArrowUp />
              </Button>
            </form>
          </aside>
          {stage === 'Review' && result ? (
            <Review
              key={
                result.id +
                String(
                  result.steps.findIndex(step => step.status === 'needs_you'),
                )
              }
              result={result}
              busy={busy}
              openCall={openCall}
              onMatch={onMatch}
              openDocument={openDocument}
              resume={(ordinal, skip, note) =>
                void run(async () => {
                  const next = await invoke<Result>('workflow_continue', {
                    runId: result.id,
                    ordinal,
                    skip,
                    note,
                  });
                  setResult(next);
                  await reload();
                })
              }
              onPlan={q =>
                void run(async () => {
                  await onPlan(q);
                  notify('Added to call plan.');
                })
              }
            />
          ) : (
            <div className="workflow-steps">
              <ol>
                {steps.map((step, i) => {
                  const Icon = icons[step.verb];
                  const detail =
                    step.verb === 'when' && draft.trigger === 'filing'
                      ? 'SEC EDGAR, checked each morning'
                      : step.verb === 'test'
                        ? 'Leaves a note instead of guessing'
                        : step.verb === 'call'
                          ? 'Plan only · approval required to dial'
                          : step.verb === 'draft'
                            ? 'Figures inserted by code'
                            : '';
                  return (
                    <li key={i}>
                      <button
                        data-active={selectedIndex === i}
                        aria-pressed={selectedIndex === i}
                        onClick={() => {
                          highlight(i);
                          if (step.verb === 'when') setAssumption('trigger');
                          else edit({ index: i, step });
                        }}
                      >
                        <span>
                          <Icon />
                        </span>
                        <div>
                          <p>
                            <strong>{step.verb}</strong> {step.sentence}
                          </p>
                          <div>
                            <span className="type-mono-meta">
                              {step.permission}
                            </span>
                            {[
                              step.params.each && 'For each company',
                              step.params.ifMissing &&
                                step.verb !== 'call' &&
                                'If evidence is missing',
                              detail,
                            ]
                              .filter(Boolean)
                              .join(' · ')}
                          </div>
                        </div>
                        {step.params.edited ? (
                          <Tag outline>Yours</Tag>
                        ) : step.params.assumed ? (
                          <Tag outline>Assumed</Tag>
                        ) : null}
                      </button>
                      {stage === 'Rehearse' && result?.steps[i] && (
                        <p className="workflow-result">
                          {result.steps[i].result}
                        </p>
                      )}
                    </li>
                  );
                })}
              </ol>
              {stage === 'Rehearse' ? (
                <Button disabled={!result} onClick={() => show('Review')}>
                  Review rehearsal
                </Button>
              ) : (
                <footer>
                  <Button variant="primary" onClick={() => addStep('read')}>
                    <Plus />
                    Step
                  </Button>
                  <Button
                    variant="ghost"
                    onClick={() => addStep('ask', { ifMissing: true })}
                  >
                    <GitBranch />
                    If
                  </Button>
                  <Button
                    variant="ghost"
                    onClick={() => addStep('read', { each: true })}
                  >
                    <Repeat />
                    For each
                  </Button>
                  <Button variant="ghost" onClick={() => addStep('ask')}>
                    <Clock />
                    Wait
                  </Button>
                </footer>
              )}
            </div>
          )}
          <aside className="workflow-rules">
            <header>
              <h3>{callStep ? 'Questions for the call' : 'Open questions'}</h3>
              <button
                className="text-action"
                onClick={() => setAssumption('questions')}
              >
                Paste a list
              </button>
            </header>
            <ol>
              {draft.questions.map((q, i) => (
                <li key={i}>
                  <button onClick={() => setAssumption('questions')}>
                    {q}
                  </button>
                </li>
              ))}
            </ol>
            <form
              onSubmit={e => {
                e.preventDefault();
                if (question.trim()) {
                  patch({
                    questions: [...draft.questions, question.trim()],
                  });
                  write('');
                }
              }}
            >
              <Plus />
              <input
                placeholder="Add a question"
                aria-label="Add a question"
                value={question}
                onChange={e => write(e.target.value)}
              />
            </form>
            <hr />
            {callStep && (
              <>
                <h3>Line</h3>
                <section>
                  <strong>No line selected</strong>
                  <small>Choose a line when reviewing the call plan.</small>
                  <code>Preparing a plan never dials</code>
                </section>
                <hr />
              </>
            )}
            <h3>What steps may do</h3>
            <dl>
              <dt>Read, Compare, Calculate, Draft, Tell</dt>
              <dd>Run alone</dd>
              <dt>Test</dt>
              <dd>Stops when unsure</dd>
              <dt>Call, Fetch</dt>
              <dd>Ask you each time</dd>
              <dt>Ask</dt>
              <dd>Waits for you</dd>
              <dt>Trades and payments</dt>
              <dd>Never a step</dd>
            </dl>
          </aside>
        </div>
      )}
      {drawer && (
        <Dialog
          title="Workflows and runs"
          onClose={() => setAssumption(undefined)}
        >
          <Button onClick={newWorkflow}>
            <Plus />
            New workflow
          </Button>
          {listing.items.map(item => (
            <div key={item.id} className="workflow-saved">
              <Button onClick={() => open(item)}>
                {item.draft.title} · v{item.version} ·{' '}
                {item.enabled ? 'On' : 'Paused'}
              </Button>
              {listing.runs
                .filter(r => r.workflow === item.id)
                .map(r => (
                  <button
                    key={r.id}
                    onClick={() => {
                      open(item);
                      review(r.id);
                    }}
                  >
                    {date(r.at)} · v{r.version} ·{' '}
                    {r.status.replaceAll('_', ' ')}
                  </button>
                ))}
            </div>
          ))}
        </Dialog>
      )}
      {editing && (
        <Dialog title="Edit step" onClose={() => edit(undefined)}>
          <form
            className="workflow-fields"
            onSubmit={e => {
              e.preventDefault();
              applyStep(editing);
            }}
          >
            <select
              value={editing.step.verb}
              aria-label="Step verb"
              onChange={e =>
                edit({
                  ...editing,
                  step: { ...editing.step, verb: e.target.value as Verb },
                })
              }
            >
              {verbs.slice(1).map(v => (
                <option key={v}>{v}</option>
              ))}
            </select>
            <small>{permissions[editing.step.verb]}</small>
            <textarea
              required
              value={editing.step.sentence}
              aria-label="Sentence"
              onChange={e =>
                edit({
                  ...editing,
                  step: { ...editing.step, sentence: e.target.value },
                })
              }
            />
            {(['ifMissing', 'each'] as const).map(k => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={editing.step.params[k]}
                  onChange={e =>
                    edit({
                      ...editing,
                      step: {
                        ...editing.step,
                        params: {
                          ...editing.step.params,
                          [k]: e.target.checked,
                        },
                      },
                    })
                  }
                />
                {k === 'ifMissing'
                  ? 'Only if evidence is missing'
                  : 'For each company'}
              </label>
            ))}
            <Button type="submit" variant="primary">
              Save step
            </Button>
            {editing.index < steps.length && (
              <Button
                onClick={() => {
                  highlight(undefined);
                  patch({ steps: steps.filter((_, i) => i !== editing.index) });
                  edit(undefined);
                }}
              >
                Remove step
              </Button>
            )}
          </form>
        </Dialog>
      )}
      {draft && assumption && assumption !== 'list' && (
        <Configure
          draft={draft}
          kind={assumption}
          close={() => setAssumption(undefined)}
          save={patch}
        />
      )}
    </>
  );
}

function Configure({
  draft,
  kind,
  close,
  save,
}: {
  draft: Draft;
  kind: 'questions' | 'trigger' | 'output';
  close: () => void;
  save: (d: Partial<Draft>) => void;
}) {
  const [value, set] = useState(
    kind === 'questions'
      ? draft.questions.join('\n')
      : kind === 'output'
        ? draft.output
        : draft.forms.join(', '),
  );
  const [trigger, choose] = useState(draft.trigger);
  const [hour, time] = useState(draft.hour);
  const [interval, repeat] = useState(draft.interval);
  const [at, dateAt] = useState(draft.at);
  const forms = value
    .split(',')
    .map(s => s.trim())
    .filter(Boolean);
  const when =
    trigger === 'filing'
      ? 'a watchlist company files a ' + forms.join(' or ')
      : trigger === 'manual'
        ? 'I run this by hand'
        : trigger === 'once' && at
          ? 'the date arrives · ' + date(at)
          : trigger === 'interval'
            ? 'every ' + interval / 3600 + ' hours'
            : labels[trigger].replace(/^When /, '');
  function commit() {
    if (kind === 'questions')
      save({
        questions: value
          .split('\n')
          .map(q => q.trim())
          .filter(Boolean),
      });
    else {
      const steps = draft.steps.map(s =>
        s.verb === (kind === 'trigger' ? 'when' : 'draft')
          ? {
              ...s,
              sentence: kind === 'trigger' ? when : value,
              params: { ...s.params, edited: true, assumed: false },
            }
          : s,
      );
      save(
        kind === 'trigger'
          ? { steps, trigger, at, hour, interval, forms }
          : { steps, output: value },
      );
    }
    close();
  }
  return (
    <Dialog
      title={
        kind === 'questions'
          ? draft.steps.some(step => step.verb === 'call')
            ? 'Questions for the call'
            : 'Open questions'
          : kind === 'trigger'
            ? 'When to run'
            : 'What to make'
      }
      onClose={close}
    >
      <form
        className="workflow-fields"
        onSubmit={e => {
          e.preventDefault();
          commit();
        }}
      >
        {kind === 'trigger' ? (
          <>
            <select
              aria-label="Trigger"
              value={trigger}
              onChange={e => choose(e.target.value as Draft['trigger'])}
            >
              {(Object.keys(labels) as Draft['trigger'][]).map(k => (
                <option value={k} key={k}>
                  {labels[k]}
                </option>
              ))}
            </select>
            {trigger === 'once' && (
              <label>
                Date and time
                <input
                  type="datetime-local"
                  required
                  value={
                    at
                      ? new Date(
                          (at - new Date(at * 1000).getTimezoneOffset() * 60) *
                            1000,
                        )
                          .toISOString()
                          .slice(0, 16)
                      : ''
                  }
                  onChange={e =>
                    dateAt(
                      e.target.value
                        ? new Date(e.target.value).getTime() / 1000
                        : null,
                    )
                  }
                />
              </label>
            )}
            {trigger === 'interval' && (
              <label>
                Hours between runs
                <input
                  type="number"
                  required
                  min={1}
                  max={8760}
                  value={interval / 3600}
                  onChange={e => repeat(Number(e.target.value) * 3600)}
                />
              </label>
            )}
            {trigger === 'filing' && (
              <>
                <label>
                  Filing types
                  <input
                    required
                    value={value}
                    onChange={e => set(e.target.value)}
                  />
                </label>
                <label>
                  Check at
                  <select
                    value={hour}
                    onChange={e => time(Number(e.target.value))}
                  >
                    {Array.from({ length: 24 }, (_, h) => (
                      <option key={h} value={h}>
                        {daily(h)}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
          </>
        ) : (
          <textarea
            aria-label={kind}
            required={kind === 'output'}
            placeholder="One question per line"
            value={value}
            onChange={e => set(e.target.value)}
          />
        )}
        <Button variant="primary" type="submit">
          Save changes
        </Button>
      </form>
    </Dialog>
  );
}
