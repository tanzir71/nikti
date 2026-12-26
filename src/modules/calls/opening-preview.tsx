import { useState } from 'react';
import { LoaderCircle, Play, Square } from 'lucide-react';
import { Button } from '@/ui';
import { desktop as invoke } from '@/lib/ipc';
import type { Call, Inbox } from './model';
import { useExcerpt } from './use-excerpt';

export function OpeningPreview({
  call,
  profile,
  refresh,
}: {
  call: Call;
  profile: NonNullable<Inbox['speaking']>;
  refresh: () => void;
}) {
  const [error, fail] = useState('');
  const [busy, wait] = useState(false);
  const player = useExcerpt(call.id, fail, {
    expected: call.opening,
    index: profile.index,
  });
  const loading = !!player.loading;
  const playing = !!player.playing;
  async function choose(index: number) {
    player.stop();
    fail('');
    wait(true);
    try {
      await invoke('call_choose_voice', { index });
      refresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <>
      <div className="opening-preview">
        <select
          aria-label="Synthetic voice"
          disabled={busy || loading}
          value={profile.index}
          onChange={e => {
            if (e.nativeEvent.isTrusted && document.hasFocus())
              void choose(Number(e.target.value));
          }}
        >
          {Array.from({ length: profile.count }, (_, i) => (
            <option key={i} value={i}>
              Voice {i + 1}
            </option>
          ))}
        </select>
        <Button
          disabled={busy || loading || !call.plan.callback.trim()}
          onClick={e => {
            if (e.isTrusted) void player.play('opening');
          }}
        >
          {loading ? <LoaderCircle /> : playing ? <Square /> : <Play />}
          {loading ? 'Preparing…' : playing ? 'Stop preview' : 'Hear opening'}
        </Button>
        <small>
          {call.plan.callback.trim()
            ? 'On this device · No call'
            : 'Add your callback number first'}
        </small>
      </div>
      {error && <p role="alert">{error}</p>}
    </>
  );
}
