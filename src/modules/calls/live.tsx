import { useCallback, useEffect, useRef, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { Pause, Play, Square } from 'lucide-react';
import { Button, Dialog, VerdictChip } from '@/ui';
import { TranscriptSession } from './transcript-session';
import { ExplainDialog } from '@/modules/claims/explain';
import { useExcerpt } from './use-excerpt';
import { TopBar } from '@/app/top-bar';
import { type Capture, prepare, windowsPlayback } from './capture';
import { clock, type Call, type Turn } from './model';

type Props = {
  call: Call;
  notices: number;
  onActivity: () => void;
  voice: boolean;
  windowsLoopback?: boolean;
  screenOnDevice?: boolean;
  notice: boolean;
  close: () => void;
};
export function Live({
  call,
  notices,
  onActivity,
  voice,
  windowsLoopback = false,
  screenOnDevice = false,
  notice,
  close,
}: Props) {
  const listen = call.kind === 'listen';
  const ended = call.status === 'ended';
  const [running, start] = useState(!ended && call.status === 'questions');
  const [paused, pause] = useState(false);
  const [screenAnswers, setScreenAnswers] = useState(false);
  const [record, enable] = useState(voice);
  const nativeAvailable = listen && windowsLoopback;
  const [input, setInput] = useState(nativeAvailable ? 'windows' : 'system');
  const native = record && nativeAvailable && input === 'windows';
  const [turns, update] = useState<Turn[]>([]);
  const [figureId, explain] = useState<string>();
  const [time, tick] = useState(0);
  const [levels, show] = useState<number[]>(Array(32).fill(0));
  const [error, fail] = useState('');
  const [note, type] = useState('');
  const [speaker, label] = useState(listen ? 'Speaker' : 'Other party');
  const [rename, edit] = useState<Turn>();
  const [busy, wait] = useState(false);
  const mounted = useRef(false);
  const active = useRef(false);
  const source = useRef<Capture | null>(null);
  const id = call.id;
  const player = useExcerpt(id, fail);
  const refresh = useCallback(
    async () => update(await invoke<Turn[]>('call_transcript', { id })),
    [id],
  );
  useEffect(() => {
    void refresh().catch(e => fail(String(e)));
  }, [refresh]);
  useEffect(() => {
    if (!running || paused) return;
    const timer = window.setInterval(() => tick(t => t + 1000), 1000);
    return () => clearInterval(timer);
  }, [running, paused]);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (!active.current) return;
      active.current = false;
      const capture = source.current;
      source.current = null;
      void Promise.resolve(capture?.stop())
        .finally(() => invoke('call_end', { id }))
        .catch(() => {});
    };
  }, [id]);
  async function act(fn: () => Promise<void>) {
    if (busy) return;
    wait(true);
    fail('');
    try {
      await fn();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function begin() {
    void act(async () => {
      const level = (v: number) => show(prev => [...prev.slice(1), v]);
      const updateTurns = () =>
        void refresh().catch(reason => fail(String(reason)));
      const interrupted = (reason: string) => {
        pause(true);
        fail(reason);
        if (!native) void source.current?.pause(true).catch(() => {});
      };
      const capture = !record
        ? null
        : native
          ? windowsPlayback(id, level, updateTurns, interrupted)
          : await prepare(
              id,
              !listen,
              input === 'window',
              level,
              updateTurns,
              interrupted,
            );
      if (!mounted.current) {
        await capture?.stop();
        return;
      }
      try {
        await invoke('call_begin', {
          id,
          consent: true,
          record,
          windowsLoopback: native,
        });
      } catch (e) {
        await capture?.stop();
        throw e;
      }
      if (!mounted.current) {
        try {
          await capture?.stop();
        } finally {
          await invoke('call_end', { id });
        }
        return;
      }
      active.current = true;
      source.current = capture;
      try {
        await capture?.begin();
        start(true);
      } catch (e) {
        active.current = false;
        try {
          await capture?.stop();
        } finally {
          await invoke('call_end', { id });
          close();
        }
        throw e;
      }
    });
  }
  function stop() {
    void act(async () => {
      if (running) {
        active.current = false;
        try {
          await source.current?.stop();
        } finally {
          source.current = null;
          await invoke('call_end', { id }).catch(e => {
            active.current = true;
            throw e;
          });
          start(false);
        }
      }
      close();
    });
  }
  const stamp = ended
    ? clock(Math.max(0, (call.end! - (call.start ?? call.end!)) * 1000))
    : clock(time);
  return (
    <div className="call-fullscreen">
      {figureId && (
        <ExplainDialog id={figureId} onClose={() => explain(undefined)} />
      )}
      <TopBar
        title={call.plan.title}
        status={
          running && (
            <VerdictChip tone={paused || !record ? 'unverified' : 'live'}>
              {paused
                ? 'Paused'
                : record
                  ? listen
                    ? 'Listening'
                    : 'Live'
                  : 'Notes'}{' '}
              {stamp}
            </VerdictChip>
          )
        }
        notices={notices}
        onActivity={onActivity}
        meta={
          ended
            ? 'Saved · ' + stamp
            : !running
              ? 'Ready'
              : paused
                ? 'Paused'
                : record
                  ? listen
                    ? 'System audio · no bot joins'
                    : 'Recording with consent'
                  : 'Typed notes only'
        }
      >
        {running && record && (
          <Button
            disabled={busy}
            onClick={() =>
              void act(async () => {
                if (!paused) pause(true);
                await source.current?.pause(!paused);
                if (paused) pause(false);
              })
            }
          >
            {paused ? <Play /> : <Pause />}
            {paused ? 'Resume' : 'Pause'}
          </Button>
        )}
        <Button
          variant={running ? 'primary' : 'secondary'}
          onClick={stop}
          disabled={busy}
        >
          {running && <Square />}
          {running ? 'Stop and save' : 'Back to calls'}
        </Button>
      </TopBar>
      {error && (
        <p role="alert" className="table-note">
          {error}
        </p>
      )}
      {ended && call.recovered && (
        <p className="table-note">
          Recovered after an interruption. Only completed turns are shown.
        </p>
      )}
      {!running && !ended ? (
        <div className="call-start">
          <h1>{listen ? 'Listen to a webcast' : 'Take notes on my call'}</h1>
          {listen ? (
            <p>
              {notice
                ? 'Confirm you have the right to record this session.'
                : 'Only record material you have the right to record. No bot will join.'}
            </p>
          ) : (
            <>
              <p>
                Read this out before starting, and wait for a clear yes from
                everyone.
              </p>
              <blockquote>
                {record
                  ? '“I’d like to record and transcribe our call to take notes. Is that all right with you?”'
                  : '“I’d like to take written notes without recording our call. Is that all right with you?”'}
              </blockquote>
            </>
          )}
          {voice ? (
            <>
              <label>
                <input
                  type="checkbox"
                  checked={record}
                  onChange={e => enable(e.target.checked)}
                />
                Record and transcribe locally
              </label>
              {record && (
                <>
                  <select
                    aria-label="Audio source"
                    value={input}
                    onChange={e => setInput(e.target.value)}
                  >
                    {nativeAvailable && (
                      <option value="windows">
                        Windows playback device · audio only
                      </option>
                    )}
                    <option value="system">System picker · all audio</option>
                    <option value="window">One application window</option>
                  </select>
                  <p className="call-source-detail">
                    {native
                      ? 'Includes every app and notification on your default playback device. The microphone and screen stay off.'
                      : 'Choose the source and enable audio in the system picker.' +
                        (listen
                          ? ''
                          : ' Allow microphone access to keep your voice on a separate channel.')}
                  </p>
                </>
              )}
            </>
          ) : (
            <p>
              Local speech recognition is unavailable. You can take typed notes
              here. No audio will be captured.
            </p>
          )}
          {!listen && screenOnDevice && (
            <label className="call-screen-option">
              <input
                type="checkbox"
                checked={screenAnswers}
                disabled={busy}
                onChange={event => setScreenAnswers(event.target.checked)}
              />
              <span>
                Check selected answers with the model on this device
                <small>
                  Flag possible non-public information. The model receives the
                  selected wording with digits hidden. Flagged answers are
                  replaced by the decline line.
                </small>
              </span>
            </label>
          )}
          <Button variant="primary" disabled={busy || running} onClick={begin}>
            {listen
              ? record
                ? 'I have permission · Start listening'
                : 'Start typed notes'
              : 'Consent given'}
          </Button>
        </div>
      ) : (
        <TranscriptSession
          call={call}
          turns={turns}
          running={running}
          paused={paused}
          stamp={stamp}
          record={record}
          busy={busy}
          levels={levels}
          player={player}
          timing={call.timing ?? undefined}
          explain={explain}
          edit={edit}
          copy={text =>
            void navigator.clipboard.writeText(text).catch(e => fail(String(e)))
          }
          onAnswer={async (question, turn) => {
            let saved = false;
            await act(async () => {
              await invoke('call_answer', {
                id,
                turn,
                screenOnDevice: screenAnswers,
                question,
              });
              await refresh();
              saved = true;
            });
            return saved;
          }}
        >
          {running && (
            <form
              className="call-note"
              onSubmit={e => {
                e.preventDefault();
                void act(async () => {
                  await invoke('call_note', { id, speaker, text: note });
                  type('');
                  await refresh();
                });
              }}
            >
              <input
                required
                maxLength={120}
                value={speaker}
                onChange={e => label(e.target.value)}
                aria-label="Speaker"
              />
              <input
                maxLength={8000}
                aria-label="Add a note"
                value={note}
                onChange={e => type(e.target.value)}
                placeholder="Add a note or paste a sentence"
              />
              <Button type="submit" disabled={busy || !note.trim()}>
                Add note
              </Button>
            </form>
          )}
        </TranscriptSession>
      )}
      {rename && (
        <Dialog title="Name this speaker" onClose={() => edit(undefined)}>
          <form
            className="workflow-fields"
            onSubmit={e => {
              e.preventDefault();
              void act(async () => {
                await invoke('call_speaker', {
                  id,
                  turn: rename.id,
                  speaker: rename.speaker,
                });
                edit(undefined);
                await refresh();
              });
            }}
          >
            <input
              required
              value={rename.speaker}
              onChange={e => edit({ ...rename, speaker: e.target.value })}
            />
            <Button type="submit">Save name</Button>
          </form>
        </Dialog>
      )}
    </div>
  );
}
