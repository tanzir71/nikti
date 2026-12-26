import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  Check,
  CircleDashed,
  ShieldCheck,
  CircleCheck,
  Copy,
  Play,
  Square,
} from 'lucide-react';
import { IconButton, SegmentedControl, Tag, VerdictChip } from '@/ui';
import { clock, type Call, type Turn } from './model';
import type { useExcerpt } from './use-excerpt';

type SessionProps = {
  call: Call;
  turns: Turn[];
  running: boolean;
  paused: boolean;
  record: boolean;
  busy: boolean;
  levels: number[];
  stamp: string;
  player?: ReturnType<typeof useExcerpt>;
  explain?: (id: string) => void;
  edit?: (turn: Turn) => void;
  onAnswer?: (index: number, turn: string) => Promise<boolean>;
  copy?: (text: string) => void;
  children?: ReactNode;
  asking?: number;
  speaking?: string;
  timing?: { hearing: number; thinking: number; speaking: number };
  roles?: Record<string, string>;
};

const filters = ['Transcript', 'Speakers', 'Numbers only'] as const;
function Wave({ levels }: { levels: number[] }) {
  return (
    <div className="voice-wave" aria-label="Audio level">
      {levels.map((level, i) => (
        <i
          key={i}
          style={{ height: Math.max(2, Math.min(24, Math.round(level * 180))) }}
        />
      ))}
    </div>
  );
}

function TranscriptLine({ turn }: { turn: Turn }) {
  const { claim, text } = turn;
  if (!claim) return <>{text}</>;
  if (!claim.statement) return <strong>{text}</strong>;
  const pieces = [];
  let at = 0;
  for (const item of [claim, ...(claim.extraClaims ?? [])]) {
    if (!item.statement) continue;
    const start = text.indexOf(item.statement, at);
    if (start < 0) continue;
    pieces.push(
      text.slice(at, start),
      <strong key={start}>{item.statement}</strong>,
    );
    at = start + item.statement.length;
  }
  return (
    <>
      {pieces}
      {text.slice(at)}
    </>
  );
}

export function TranscriptSession({
  call,
  turns,
  running,
  paused,
  record,
  busy,
  levels,
  stamp,
  player,
  explain,
  edit,
  onAnswer,
  copy,
  children,
  asking,
  speaking,
  timing,
  roles,
}: SessionProps) {
  const listen = call.kind === 'listen';
  const ended = call.status === 'ended';
  const [filter, setFilter] = useState<(typeof filters)[number]>('Transcript');
  const [selected, select] = useState('');
  const bottom = useRef<HTMLDivElement>(null);
  const transcript = useRef<HTMLDivElement>(null);
  const [jump, jumpTo] = useState<Turn>();
  const follow = useRef(true);
  function showTurn(turn: Turn) {
    follow.current = false;
    setFilter('Transcript');
    select(turn.id);
    jumpTo(turn);
  }
  useEffect(() => {
    if (!jump) return;
    const row = transcript.current?.querySelector<HTMLElement>(
      '[data-selected="true"]',
    );
    row?.scrollIntoView({ block: 'center' });
    row
      ?.querySelector<HTMLButtonElement>('.turn-text')
      ?.focus({ preventScroll: true });
    jumpTo(undefined);
  }, [jump]);
  useEffect(() => {
    if (running && follow.current && filter === 'Transcript')
      bottom.current?.scrollIntoView({ block: 'nearest' });
  }, [turns.length, running, filter]);
  const claims = turns.flatMap(turn =>
    turn.claim
      ? [turn.claim, ...(turn.claim.extraClaims ?? [])].map((claim, index) => ({
          ...turn,
          claim,
          key: turn.id + '/' + index,
          text: claim.statement ?? turn.text,
        }))
      : [],
  );
  const questions = call.plan.questions;
  const selectedTurn =
    turns.find(t => t.id === selected) ??
    turns.filter(t => !t.marker && t.speaker !== 'You').at(-1);
  const ideas = claims
    .filter(t =>
      ['disputed', 'contradicted', 'unverified'].includes(t.claim!.status),
    )
    .slice(-3);
  const visible =
    filter === 'Numbers only'
      ? turns.filter(turn => /\p{Nd}/u.test(turn.text))
      : turns;

  const speakers = new Map<string, Turn[]>();
  if (filter === 'Speakers')
    for (const turn of turns) {
      const list = speakers.get(turn.speaker) ?? [];
      list.push(turn);
      speakers.set(turn.speaker, list);
    }
  const answers = questions.map((question, i) =>
    turns.find(t =>
      t.claim?.questionIndex === undefined
        ? t.question === question.text
        : t.claim.questionIndex === i,
    ),
  );
  return (
    <div className="live-layout" data-listen={listen}>
      <section>
        {listen && (
          <header>
            <SegmentedControl
              label="Transcript view"
              value={filter}
              onChange={value => {
                player?.stop();
                setFilter(value);
              }}
              options={filters.map(value => ({ label: value, value }))}
            />
            {running && record && (
              <>
                <Wave levels={paused ? [] : levels} />
                <small>
                  {paused ? 'Listening paused' : 'Hearing on this device'}
                </small>
              </>
            )}
          </header>
        )}
        <div
          className="call-transcript"
          ref={transcript}
          onScroll={event => {
            const panel = event.currentTarget;
            follow.current =
              panel.scrollHeight - panel.scrollTop - panel.clientHeight < 36;
          }}
        >
          {!listen &&
            (call.consent || (running && call.kind === 'copilot')) &&
            !turns.some(t => t.marker?.startsWith('Consent recorded')) && (
              <div className="turn-marker">
                <Check />
                Consent recorded{' '}
                {call.consent
                  ? new Date(call.consent * 1000).toLocaleTimeString()
                  : 'at start'}
              </div>
            )}
          {filter === 'Speakers'
            ? [...speakers].map(([name, items]) => (
                <section className="speaker-group" key={name}>
                  <h3>
                    {name}
                    <small>
                      {items.length} {items.length === 1 ? 'turn' : 'turns'}
                    </small>
                  </h3>
                  {items.map(t => (
                    <button
                      key={t.id}
                      title={t.text}
                      onClick={() => showTurn(t)}
                    >
                      <time>{clock(t.from)}</time>
                    </button>
                  ))}
                </section>
              ))
            : visible.map(t => (
                <div
                  key={t.id}
                  className="call-turn"
                  data-selected={selected === t.id}
                  data-agent={call.kind === 'agent' && t.speaker === 'Agent'}
                >
                  {ended &&
                  player &&
                  call.hasAudio &&
                  t.to > t.from &&
                  (!t.marker || t.marker === 'Answer captured') ? (
                    <button
                      className="turn-play"
                      type="button"
                      disabled={!!player.loading}
                      aria-label={
                        (player.playing === t.id
                          ? 'Stop audio at '
                          : 'Play audio at ') + clock(t.from)
                      }
                      title={
                        player.playing === t.id
                          ? 'Stop playback'
                          : t.to - t.from > 30000
                            ? 'Play the first 30 seconds'
                            : 'Play this turn'
                      }
                      onClick={event => {
                        if (event.isTrusted) void player.play(t.id);
                      }}
                    >
                      <time>{clock(t.from)}</time>
                      {player.loading === t.id ? (
                        '…'
                      ) : player.playing === t.id ? (
                        <Square />
                      ) : (
                        <Play />
                      )}
                    </button>
                  ) : (
                    <time>{clock(t.from)}</time>
                  )}
                  <button
                    className="speaker-name"
                    disabled={ended || !!t.marker || !edit}
                    onClick={() => edit?.(t)}
                  >
                    {t.speaker}
                    {roles?.[t.speaker] && <small>{roles[t.speaker]}</small>}
                  </button>
                  <div>
                    <button
                      type="button"
                      className="turn-text"
                      aria-pressed={selected === t.id}
                      onClick={() => select(t.id)}
                    >
                      {listen ? <TranscriptLine turn={t} /> : t.text}
                    </button>
                    {t.marker && (
                      <div
                        className="turn-marker"
                        data-decline={t.marker.startsWith('Declined')}
                      >
                        {t.marker.startsWith('Declined') ? (
                          <ShieldCheck />
                        ) : (
                          <Check />
                        )}
                        {t.claim?.questionIndex !== undefined
                          ? 'Answer ' +
                            (t.claim.questionIndex + 1) +
                            ' captured'
                          : t.marker}
                      </div>
                    )}
                  </div>
                </div>
              ))}
          {filter === 'Numbers only' && !visible.length && (
            <small>No figures in the transcript yet.</small>
          )}
          {running && record && !paused && filter === 'Transcript' && (
            <div className="call-turn turn-hearing">
              <time>{stamp}</time>
              {!listen && speaking && (
                <span className="speaker-name">{speaking}</span>
              )}
              <div>
                <Wave levels={levels} />
                <small>
                  {speaking ? (listen ? speaking : 'Speaking') : 'Listening'}
                </small>
              </div>
            </div>
          )}
          {ended && call.hash && (
            <code className="report-hash">
              {call.hasAudio ? 'Audio' : 'Transcript'} · SHA256 {call.hash}
            </code>
          )}
          <div ref={bottom} />
        </div>
        {children}
      </section>
      <aside>
        {listen ? (
          <>
            <header>
              <h2>Claims caught</h2>
              <Tag>{claims.length}</Tag>
              <small>
                {ended ? 'Saved with transcript' : 'Checked as they are said'}
              </small>
            </header>
            {claims.map(t => (
              <article key={t.key} data-status={t.claim.status}>
                <header>
                  <VerdictChip
                    tone={
                      t.claim.status === 'tracked'
                        ? 'unverified'
                        : t.claim.status
                    }
                  >
                    {t.claim.status.charAt(0).toUpperCase() +
                      t.claim.status.slice(1)}
                  </VerdictChip>
                  <button
                    type="button"
                    className="turn-jump"
                    aria-label={'Show transcript at ' + clock(t.from)}
                    onClick={() => showTurn(t)}
                  >
                    <time>{clock(t.from)}</time>
                  </button>
                </header>
                <strong>{t.text}</strong>
                <p>{t.claim.detail}</p>
                {t.claim.figureId && explain && (
                  <button
                    className="text-action"
                    type="button"
                    onClick={() =>
                      t.claim.figureId && explain(t.claim.figureId)
                    }
                  >
                    Explain this number
                  </button>
                )}
              </article>
            ))}
            {ideas.length > 0 && <h2>Worth asking in the Q&amp;A</h2>}
            {ideas.map(t => {
              const question =
                t.claim.status === 'contradicted'
                  ? 'How do you reconcile “' + t.text + '” with the filing?'
                  : t.claim.status === 'disputed'
                    ? 'What explains the difference between “' +
                      t.text +
                      '” and the filed figures?'
                    : 'Which public filing supports “' + t.text + '”?';
              return (
                <button
                  key={t.key}
                  className="call-idea"
                  title="Copy question"
                  disabled={!copy}
                  onClick={() => copy?.(question)}
                >
                  {question}
                  <Copy />
                </button>
              );
            })}
          </>
        ) : (
          <>
            <header>
              <h2>Questions</h2>
              <small>
                {answers.filter(Boolean).length} of {questions.length} answered
              </small>
            </header>
            {questions.map((q, i) => {
              const answer = answers[i];
              return (
                <article
                  key={i}
                  className="answer-check"
                  data-answered={!!answer}
                  data-asking={!answer && asking === i}
                >
                  {onAnswer && !ended && !answer ? (
                    <IconButton
                      label="Use selected turn as answer"
                      disabled={
                        !selectedTurn ||
                        selectedTurn.speaker === 'You' ||
                        !!selectedTurn.marker ||
                        busy
                      }
                      onClick={() => {
                        if (selectedTurn)
                          void onAnswer(i, selectedTurn.id).then(ok => {
                            if (ok) select('');
                          });
                      }}
                    >
                      <CircleDashed />
                    </IconButton>
                  ) : answer ? (
                    <CircleCheck aria-label="Answered" />
                  ) : (
                    <CircleDashed aria-label="Unanswered" />
                  )}
                  <div>
                    {q.text}
                    {!answer && asking === i && <small>Asking now</small>}
                    {answer && (
                      <>
                        <button
                          type="button"
                          className="answer-link"
                          onClick={() => showTurn(answer)}
                          title={'Show transcript at ' + clock(answer.from)}
                        >
                          {answer.text}
                        </button>
                        <VerdictChip tone="unverified">
                          From a person, not a filing
                        </VerdictChip>
                      </>
                    )}
                  </div>
                </article>
              );
            })}
            <h2>What happens to the answers</h2>
            <p>
              {!ended && onAnswer && 'Select a turn, then tick its question. '}
              Statements from a person stay unverified until confirmed by a
              filing.
            </p>
            {timing && (
              <footer className="reply-timing">
                <Tag outline>Hearing {timing.hearing.toFixed(1)} s</Tag>
                <Tag outline>Thinking {timing.thinking.toFixed(1)} s</Tag>
                <Tag outline>Speaking {timing.speaking.toFixed(1)} s</Tag>
                <Tag outline>All on this device</Tag>
              </footer>
            )}
          </>
        )}
      </aside>
    </div>
  );
}
