import { useEffect, useState } from 'react';
import { PhoneLine } from './phone-line';
import type { Network } from './data';
import { PhoneOff } from 'lucide-react';
import { desktop as invoke } from '@/lib/ipc';
import { Button } from '@/ui';

type Restriction = { number: string; at: number; requested: boolean };

export function CallSettings({
  sample,
  network,
  onLineChanged,
}: {
  sample: boolean;
  network?: Network;
  onLineChanged: () => void;
}) {
  const [entries, setEntries] = useState<Restriction[]>();
  const [phone, setPhone] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [refresh, reload] = useState(0);

  useEffect(() => {
    let active = true;
    setEntries(undefined);
    setError('');
    setPhone('');
    if (sample) return;
    void invoke<Restriction[]>('call_blocked_numbers')
      .then(rows => {
        if (active) setEntries(rows);
      })
      .catch(reason => {
        if (active) setError(String(reason));
      });
    return () => {
      active = false;
    };
  }, [sample, refresh]);

  async function change(remove?: Restriction) {
    if (sample || busy || !document.hasFocus()) return;
    setBusy(true);
    setError('');
    try {
      setEntries(
        await invoke<Restriction[]>('call_set_blocked', {
          number: remove?.number ?? phone.trim(),
          removeAt: remove?.at ?? null,
        }),
      );
      if (!remove) setPhone('');
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <section className="device-card">
        <h2>Calls</h2>
        <p>
          Prepare a plan, listen to a webcast or take notes during a call you
          make yourself. These options do not need a phone line.
          {sample && ' Return to your workspace to manage a SIP line.'}
        </p>
      </section>
      {!sample && (
        <PhoneLine
          line={network ? (network.sip ?? null) : undefined}
          offline={network?.offline ?? true}
          refresh={onLineChanged}
        />
      )}
      <section className="device-card call-restrictions">
        <h2>
          <PhoneOff aria-hidden="true" /> Do not call
        </h2>
        {sample ? (
          <p>Return to your workspace to manage blocked numbers.</p>
        ) : (
          <>
            <p>
              Blocking a number cancels its scheduled agent calls. The list
              stays on this device.
            </p>
            <form
              onSubmit={event => {
                event.preventDefault();
                if (event.nativeEvent.isTrusted) void change();
              }}
            >
              <label htmlFor="block-phone">International number</label>
              <input
                id="block-phone"
                type="tel"
                autoComplete="off"
                placeholder="+1 202 555 0148"
                required
                maxLength={40}
                value={phone}
                disabled={busy}
                onChange={event => setPhone(event.target.value)}
              />
              <Button type="submit" disabled={busy || !phone.trim()}>
                Block number
              </Button>
            </form>
            {error && (
              <p role="alert">
                {error}{' '}
                <Button variant="ghost" onClick={() => reload(n => n + 1)}>
                  Refresh list
                </Button>
              </p>
            )}
            {!entries && !error && (
              <small role="status">Loading numbers…</small>
            )}
            {entries?.length === 0 && (
              <small role="status">No blocked numbers.</small>
            )}
            {entries?.map(entry => (
              <div key={entry.number}>
                <span>
                  <code>{entry.number}</code>
                  <small>
                    {entry.requested
                      ? 'Requested on call'
                      : 'Added in Settings'}{' '}
                    · {new Date(entry.at).toLocaleDateString()}
                  </small>
                </span>
                <Button
                  variant="ghost"
                  disabled={busy}
                  aria-label={
                    'Remove ' + entry.number + ' from the do-not-call list'
                  }
                  onClick={event => {
                    if (event.isTrusted) void change(entry);
                  }}
                >
                  Remove…
                </Button>
              </div>
            ))}
          </>
        )}
      </section>
    </>
  );
}
