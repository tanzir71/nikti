import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { Providers } from './providers';
import { Button, Toggle } from '@/ui';

export type Options = {
  enabled: boolean;
  floating?: boolean;
  comparisons?: { id: string; title: string; at: number }[];
  canPlan?: boolean;
  canSpeak?: boolean;
  spoken?: boolean;
  excel?: boolean;
  previews?: { id: string; commandHash: string; canReadPage?: boolean }[];
  sites: string[];
  queue: { id: string; goal: string }[];
};
export const options = () => invoke<Options>('pilot_options');
export function Permissions({ excel }: { excel?: boolean }) {
  return (
    <section className="pilot-permissions">
      <h2>What Pilot may do</h2>
      <div>
        Read a public page<strong>On approved sites</strong>
      </div>
      <div>
        Follow a public link<strong>Review each address</strong>
      </div>
      <div>
        Type a public search<strong>Asks every time</strong>
      </div>
      <div>
        Download a file<strong>Asks every time</strong>
      </div>
      {excel && (
        <>
          <div>
            Read an Excel range<strong>Asks every time</strong>
          </div>
          <div>
            Scroll to Excel cells<strong>Only if selected</strong>
          </div>
        </>
      )}
      <div>
        Password fields<strong>Never read, never typed</strong>
      </div>
      <div>
        Pay, trade or send messages<strong>Never</strong>
      </div>
    </section>
  );
}

export function PilotSettings({ sample }: { sample: boolean }) {
  const [value, update] = useState<Options>();
  const [error, fail] = useState('');
  const [busy, wait] = useState(false);
  useEffect(() => {
    void options()
      .then(update)
      .catch(e => fail(String(e)));
  }, []);
  async function change(on: boolean, revoke?: string, spoken?: boolean) {
    wait(true);
    fail('');
    try {
      await invoke('pilot_settings', {
        on,
        revoke: revoke ?? null,
        ...(spoken !== undefined && { spoken }),
      });
      update(await options());
      window.dispatchEvent(new Event('pilot-reset'));
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <section className="device-card">
      <h2>Pilot</h2>
      <Toggle
        label="Experimental"
        checked={!!value?.enabled}
        disabled={!value || busy || sample}
        onChange={on => void change(on)}
      />
      <p>
        Read a table or bring a PDF into your Library. Pilot requests only the
        public address shown to you. No cookies, scripts, redirects or signed-in
        browser profile. On Windows, Pilot checks the Escape key while a job is
        open, even outside this window. Press it twice to stop.
      </p>
      {value?.excel && (
        <p>
          Import a range from an open Excel worksheet. Each approval covers one
          window, worksheet and range. You can allow scrolling or saving an
          image for that read. Pilot cannot edit cells.
        </p>
      )}
      {value?.enabled && !sample && (
        <>
          <Toggle
            label="Speak short status updates"
            checked={!!value.spoken}
            disabled={busy || !value.canSpeak}
            onChange={on => void change(true, undefined, on)}
          />
          <p>
            {value.canSpeak
              ? 'Pilot uses the selected local voice for fixed phrases while its window is focused. It never reads page content or your request aloud.'
              : 'The local speaking voice pack and a build with speech output are required. You can still use Pilot silently.'}
          </p>
        </>
      )}
      <Permissions excel={value?.excel} />
      {value?.enabled && !sample && <Providers />}
      <h2>Allowed sites</h2>
      {!value?.sites.length && <small>No sites approved.</small>}
      {value?.sites.map(host => (
        <div key={host}>
          {host}
          <Button
            disabled={busy || sample}
            onClick={() => void change(value.enabled, host)}
          >
            Remove
          </Button>
        </div>
      ))}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
