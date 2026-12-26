import { useState } from 'react';
import { Mic, MicOff, Pencil, Phone, PhoneOff } from 'lucide-react';
import { TopBar } from '@/app/top-bar';
import { Button, Dialog, VerdictChip } from '@/ui';
import { clock, type Call, type Turn } from './model';
import { TranscriptSession } from './transcript-session';

export type AgentAction =
  | { kind: 'take_over' | 'hang_up' }
  | { kind: 'mute'; muted: boolean }
  | { kind: 'tone'; key: string }
  | { kind: 'line'; text: string };

type Props = {
  call: Call;
  turns: Turn[];
  elapsed: number;
  levels: number[];
  muted: boolean;
  takenOver: boolean;
  speaking?: string;
  asking?: number;
  timing?: { hearing: number; thinking: number; speaking: number };
  notices: number;
  onActivity: () => void;
  onAction: (command: AgentAction) => Promise<void>;
};

// Presentation for an already active call. There is deliberately no action
// for approval, dialing, starting a recording or initiating a new call here.
export function AgentSession({
  call,
  turns,
  elapsed,
  levels,
  muted,
  takenOver,
  speaking,
  asking,
  timing,
  notices,
  onActivity,
  onAction,
}: Props) {
  const [line, write] = useState('');
  const [keypad, show] = useState(false);
  const [busy, wait] = useState(false);
  const [error, report] = useState('');
  const ended = call.status === 'ended';
  const recording = call.consent != null && call.recording;
  const control = call.kind === 'agent' && call.status === 'questions';
  const canSpeak = control && !busy && !takenOver && !muted;
  const stamp = clock(elapsed);
  async function send(command: AgentAction) {
    if (ended || call.kind !== 'agent') return;
    if (command.kind !== 'hang_up' && (!control || busy)) return;
    if (command.kind === 'line' && (!canSpeak || !command.text.trim())) return;
    report('');
    wait(true);
    try {
      await onAction(command);
      if (
        command.kind === 'take_over' ||
        command.kind === 'line' ||
        command.kind === 'hang_up'
      )
        write('');
    } catch (e) {
      report(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <div className="call-fullscreen">
      <TopBar
        title={call.plan.title}
        status={
          <VerdictChip tone={ended ? 'unverified' : 'live'}>
            {ended ? 'Ended' : 'Live'} {stamp}
          </VerdictChip>
        }
        meta={
          ended
            ? 'Call ended'
            : recording
              ? 'Recording with consent'
              : 'Not recording'
        }
        notices={notices}
        onActivity={onActivity}
      >
        {!ended && (
          <>
            <Button
              disabled={busy || !control || takenOver}
              onClick={() => void send({ kind: 'take_over' })}
            >
              <Mic />
              {takenOver ? 'You have control' : 'Take over'}
            </Button>
            <Button
              variant="danger"
              onClick={() => void send({ kind: 'hang_up' })}
            >
              <PhoneOff />
              Hang up
            </Button>
          </>
        )}
      </TopBar>
      {error && (
        <p role="alert" className="table-note">
          {error}
        </p>
      )}
      <TranscriptSession
        call={call}
        turns={turns}
        running={!ended}
        paused={false}
        stamp={stamp}
        busy={busy}
        levels={levels}
        record={recording}
        timing={timing}
        asking={ended ? undefined : asking}
        speaking={speaking}
      >
        {!ended && (
          <form
            className="call-note agent-controls"
            onSubmit={e => {
              e.preventDefault();
              void send({ kind: 'line', text: line.trim() });
            }}
          >
            <Pencil />
            <input
              aria-label="Line for the agent"
              placeholder={
                takenOver
                  ? 'You have control'
                  : muted
                    ? 'Agent muted'
                    : 'Type a line for the agent to say next'
              }
              disabled={!canSpeak}
              value={line}
              onChange={e => write(e.target.value)}
              maxLength={320}
              autoComplete="off"
            />
            {line.trim() && (
              <Button type="submit" disabled={!canSpeak}>
                Say next
              </Button>
            )}
            <Button
              variant="ghost"
              disabled={!control || busy}
              onClick={() => show(true)}
            >
              <Phone />
              Keypad
            </Button>
            <Button
              variant="ghost"
              disabled={!control || busy || takenOver}
              aria-pressed={muted}
              onClick={() => void send({ kind: 'mute', muted: !muted })}
            >
              {muted ? <Mic /> : <MicOff />}
              {muted ? 'Unmute agent' : 'Mute agent'}
            </Button>
          </form>
        )}
      </TranscriptSession>
      {!ended && keypad && (
        <Dialog title="Keypad" onClose={() => show(false)}>
          <div className="agent-keypad">
            {Array.from('123456789*0#').map(key => (
              <Button
                key={key}
                disabled={busy || !control}
                onClick={() => void send({ kind: 'tone', key })}
              >
                {key}
              </Button>
            ))}
          </div>
          <Button
            variant="danger"
            onClick={() => void send({ kind: 'hang_up' })}
          >
            <PhoneOff />
            Hang up
          </Button>
        </Dialog>
      )}
    </div>
  );
}
