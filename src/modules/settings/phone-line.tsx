import { useState } from 'react';
import { Phone, LockKeyhole } from 'lucide-react';
import { desktop as invoke } from '@/lib/ipc';
import { Button, Toggle } from '@/ui';
import type { Network } from './data';

type Action =
  | {
      kind: 'save';
      line: { server: string; port: number; user: string; password: string };
    }
  | { kind: 'remove' | 'enable' | 'disable'; host: string };

export function PhoneLine({
  line,
  offline,
  refresh,
}: {
  line: Network['sip'];
  offline: boolean;
  refresh: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, fail] = useState('');
  const [edit, show] = useState(false);
  const allowed = () => !busy && document.hasFocus();

  async function change(change: Action) {
    if (!allowed()) return;
    setBusy(true);
    fail('');
    try {
      await invoke('sip_line', { change });
      show(false);
    } catch (e) {
      // Native failures use fixed messages. Never render an IPC payload.
      fail(
        typeof e === 'string' && !e.includes('{')
          ? e
          : 'Could not change the line. Check the system keychain.',
      );
    } finally {
      refresh();
      setBusy(false);
    }
  }

  return (
    <section className="device-card sip-line">
      <h2>
        <Phone aria-hidden="true" />
        Phone line
      </h2>
      <p>
        Use an existing SIP line. The phone carrier is the one outside part.
        Registration and calling are unavailable in this build.
      </p>
      {line === undefined ? (
        <small role="status">Loading line settings…</small>
      ) : line ? (
        <>
          <div className="sip-host">
            <div>
              <code>{line.host}</code>
              <small>
                Saved line · Not registered{offline ? ' · Offline' : ''}
              </small>
            </div>
            <Button
              variant="ghost"
              disabled={busy}
              onClick={e => {
                if (e.isTrusted)
                  void change({ kind: 'remove', host: line.host });
              }}
            >
              Remove line…
            </Button>
          </div>
          <div className="sip-host">
            <div>
              <strong>Allow SIP host</strong>
              <small>
                Carrier permission is separate from approval for each call.
              </small>
            </div>
            <Toggle
              hideLabel
              label={'Allow SIP host ' + line.host}
              checked={line.enabled}
              disabled={busy}
              onChange={enabled =>
                void change({
                  kind: enabled ? 'enable' : 'disable',
                  host: line.host,
                })
              }
            />
          </div>
          <div className="sip-controls">
            <Button disabled>Test call to my own phone</Button>
            <small>Requires an active phone line.</small>
          </div>
        </>
      ) : edit ? (
        <form
          autoComplete="off"
          onSubmit={event => {
            event.preventDefault();
            if (!event.nativeEvent.isTrusted || !allowed()) return;
            const form = event.currentTarget;
            const values = new FormData(form);
            const line = {
              server: String(values.get('server') ?? '').trim(),
              port: Number(values.get('port')),
              user: String(values.get('user') ?? '').trim(),
              password: String(values.get('password') ?? ''),
            };
            (form.elements.namedItem('password') as HTMLInputElement).value =
              '';
            values.delete('password');
            void change({ kind: 'save', line });
          }}
        >
          <label>
            SIP server
            <input
              disabled={busy}
              name="server"
              placeholder="sip.example.org"
              required
              maxLength={253}
              spellCheck={false}
              autoCapitalize="none"
              dir="ltr"
            />
          </label>
          <label>
            Port
            <input
              disabled={busy}
              name="port"
              type="number"
              required
              min={1}
              max={65535}
              defaultValue={5061}
            />
          </label>
          <label className="sip-wide">
            SIP user
            <input
              disabled={busy}
              name="user"
              required
              maxLength={160}
              spellCheck={false}
              autoCapitalize="none"
              autoComplete="off"
            />
          </label>
          <label className="sip-wide">
            SIP password
            <input
              disabled={busy}
              name="password"
              required
              type="password"
              autoComplete="new-password"
              maxLength={512}
            />
          </label>
          <p className="sip-wide">
            <LockKeyhole aria-hidden="true" />
            The system keychain stores these details. Only the host appears in
            Network, with permission off.
          </p>
          <div className="sip-wide sip-controls">
            <Button type="submit" variant="primary" disabled={busy}>
              Save line…
            </Button>
            <Button
              type="button"
              variant="ghost"
              disabled={busy}
              onClick={() => {
                show(false);
                fail('');
              }}
            >
              Cancel
            </Button>
          </div>
        </form>
      ) : (
        <div className="sip-controls">
          <Button
            onClick={() => {
              show(true);
              fail('');
            }}
            disabled={busy}
          >
            Set up phone line
          </Button>
          <small>Optional for Listen and taking notes.</small>
        </div>
      )}
      {error && <p role="alert">{error}</p>}
      <div className="sip-host">
        <div>
          <strong>Use a mobile phone</strong>
          <small>Experimental · Unavailable</small>
        </div>
        <Toggle
          hideLabel
          label="Use a mobile phone"
          disabled
          checked={false}
          onChange={() => {}}
        />
      </div>
    </section>
  );
}
