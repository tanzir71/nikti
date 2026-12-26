import { useState } from 'react';
import { desktop } from '@/lib/ipc';
import { Button, Dialog, Toggle } from '@/ui';

export type Feed = {
  id: string;
  name: string;
  host: string;
  field: string;
  enabled: boolean;
  saved: boolean;
  last: number | null;
};
type Operation = 'save' | 'enable' | 'disable' | 'remove' | 'lookup';
type Props = {
  feeds: Feed[];
  offline: boolean;
  sample: boolean;
  reload: () => void;
};

export function Feeds({ feeds, offline, sample, reload }: Props) {
  const [prompt, show] = useState<{ feed: Feed; task: Operation }>();
  const [input, enter] = useState('');
  const [rows, result] = useState<string[][]>();
  const [error, fail] = useState('');
  const [busy, wait] = useState(false);
  function reset() {
    enter('');
    show(undefined);
    fail('');
    result(undefined);
  }
  function ask(feed: Feed, task: Operation) {
    reset();
    show({ feed, task });
  }
  async function run(feed: Feed, task: Operation) {
    if (busy || sample) return;
    const value = input.trim();
    enter('');
    wait(true);
    fail('');
    try {
      if (task === 'lookup') {
        result(
          await desktop<string[][]>('lookup_feed', {
            owner: feed.id,
            term: value,
          }),
        );
      } else {
        await desktop('source_key', {
          owner: feed.id,
          operation: task,
          secret: task === 'save' ? value : null,
        });
        reset();
      }
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
      reload();
    }
  }
  const { feed, task } = prompt ?? {};
  return (
    <section>
      <h2>With your own key</h2>
      <small>
        Keys stay in the operating system’s credential store. Saving a key
        leaves the source off. Each provider’s terms apply.
      </small>
      {feeds.map(f => (
        <article key={f.id}>
          <div>
            <strong>{f.name}</strong>
            <p>
              {f.host} · Sends your key and {f.field.toLowerCase()} on request
            </p>
            <small>
              {f.last
                ? 'Last fetched ' + new Date(f.last * 1000).toLocaleString()
                : 'No fetch recorded'}
            </small>
          </div>
          <Button
            variant="ghost"
            disabled={busy || sample}
            onClick={() => ask(f, 'save')}
          >
            {f.saved ? 'Replace key' : 'Add key'}
          </Button>
          {f.saved && (
            <Button
              variant="ghost"
              disabled={busy || sample}
              onClick={() => ask(f, 'remove')}
            >
              Remove
            </Button>
          )}
          <Button
            disabled={busy || sample || offline || !f.enabled}
            onClick={() => ask(f, 'lookup')}
          >
            Fetch now
          </Button>
          <Toggle
            hideLabel
            label={f.name}
            disabled={busy || sample || !f.saved}
            checked={f.enabled}
            onChange={v => ask(f, v ? 'enable' : 'disable')}
          />
        </article>
      ))}
      {feed && task && (
        <Dialog
          title={feed.name}
          onClose={() => {
            if (!busy) reset();
          }}
        >
          {error && <p role="alert">{error}</p>}
          {rows ? (
            <>
              <p>From {feed.host}</p>
              <div className="feed-rows">
                {rows.map((row, i) => (
                  <p key={i}>{row.join(' · ')}</p>
                ))}
              </div>
              <Button onClick={reset}>Done</Button>
            </>
          ) : (
            <form
              className="feed-prompt"
              onSubmit={e => {
                e.preventDefault();
                void run(feed, task);
              }}
            >
              {task === 'save' ? (
                <>
                  <p>
                    Only {feed.host} can receive this key. It stays out of the
                    workspace, request log and backups.
                  </p>
                  <input
                    autoFocus
                    required
                    type="password"
                    maxLength={512}
                    value={input}
                    aria-label="Provider key"
                    spellCheck={false}
                    autoComplete="off"
                    placeholder="Provider key"
                    onChange={e => enter(e.target.value)}
                  />
                </>
              ) : task === 'lookup' ? (
                <>
                  <p>
                    Send this {feed.field.toLowerCase()} and your saved key to{' '}
                    {feed.host} for a one-time preview.
                  </p>
                  <input
                    autoFocus
                    required
                    maxLength={40}
                    value={input}
                    aria-label={feed.field}
                    autoComplete="off"
                    placeholder={feed.field}
                    onChange={e => enter(e.target.value)}
                  />
                </>
              ) : task === 'remove' ? (
                <p>
                  Remove the saved key from this device and disable {feed.host}?
                </p>
              ) : (
                <p>
                  {task === 'enable'
                    ? 'Allow requests to'
                    : 'Block requests to'}{' '}
                  {feed.host}?
                </p>
              )}
              <footer>
                <Button disabled={busy} onClick={reset}>
                  Cancel
                </Button>
                <Button type="submit" variant="primary" disabled={busy}>
                  {
                    {
                      save: 'Save key',
                      lookup: 'Fetch now',
                      enable: 'Allow',
                      disable: 'Block',
                      remove: 'Remove key',
                    }[task]
                  }
                </Button>
              </footer>
            </form>
          )}
        </Dialog>
      )}
    </section>
  );
}
