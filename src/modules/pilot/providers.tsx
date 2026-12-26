import { useState, useEffect } from 'react';
import { desktop } from '@/lib/ipc';
import { Button, Dialog } from '@/ui';

type Provider = {
  id: string;
  command: string;
  arguments: string[];
  workingDirectory: string;
  commandHash: string;
  playwright?: boolean;
  previews?: boolean;
  pages?: boolean;
};

function Command({ server }: { server: Provider }) {
  return (
    <dl className="provider-spec">
      <dt>Executable</dt>
      <dd>{server.command}</dd>
      <dt>Arguments</dt>
      <dd>
        {server.arguments.length ? JSON.stringify(server.arguments) : 'None'}
      </dd>
      <dt>Working folder</dt>
      <dd>{server.workingDirectory}</dd>
      <dt>SHA-256</dt>
      <dd>{server.commandHash}</dd>
    </dl>
  );
}

export function Providers() {
  const [servers, list] = useState<Provider[]>([]);
  const [previews, permit] = useState(false);
  const [pages, permitPages] = useState(false);
  const [pending, ask] = useState<Provider>();
  const [tools, show] = useState<string[]>();
  const [error, fail] = useState('');
  const [busy, wait] = useState(false);
  const load = () => desktop<Provider[]>('mcp_servers').then(list);
  useEffect(() => {
    void load().catch(e => fail(String(e)));
  }, []);
  async function run(action: () => Promise<void>) {
    if (busy) return;
    wait(true);
    fail('');
    show(undefined);
    try {
      await action();
    } catch (e) {
      fail(String(e));
    } finally {
      await load().catch(e => fail(String(e)));
      wait(false);
    }
  }
  const pick = (playwright: boolean) =>
    void run(async () => {
      const server = await desktop<Provider | null>('mcp_pick', { playwright });
      permit(false);
      permitPages(false);
      ask(server ?? undefined);
    });
  const forget = (id: string) =>
    void run(async () => {
      ask(undefined);
      await desktop('mcp_forget', { id });
    });
  return (
    <section className="pilot-providers">
      <h2>Local MCP servers</h2>
      <p>
        List tools on a server you trust. You can also enable optional read-only
        previews for Playwright. Each preview needs its own approval.
      </p>
      <footer>
        <Button disabled={busy} onClick={() => pick(true)}>
          Playwright MCP
        </Button>
        <Button disabled={busy} onClick={() => pick(false)}>
          Choose a local server
        </Button>
      </footer>
      <small>
        Playwright requires Node.js 18 or later and a local cli.js. No package
        is installed here.
      </small>
      {error && <p role="alert">{error}</p>}
      {tools && (
        <section>
          <h3>Advertised tools</h3>
          <p>{tools.join(', ') || 'No tools reported'}</p>
        </section>
      )}
      {servers.map(server => (
        <details key={server.id}>
          <summary>
            {server.command.split(/[\\/]/).at(-1)} ·{' '}
            {server.commandHash.slice(0, 12)}
          </summary>
          <Command server={server} />
          <p>
            {server.pages
              ? 'Playwright · Review each page, search or extract'
              : server.previews
                ? 'Playwright · Snapshot and screenshot only, with approval'
                : 'Discovery only'}
          </p>
          <Button disabled={busy} onClick={() => forget(server.id)}>
            Forget command
          </Button>
        </details>
      ))}
      {pending && (
        <Dialog
          title="Start this local server once?"
          onClose={() => forget(pending.id)}
        >
          <p>
            This program runs with your operating system permissions and
            controls its own network access. Its traffic is outside the app’s
            network log. Only run software you trust.
          </p>
          <Command server={pending} />
          <p>
            Discovery lists tools once. The app supplies no workspace documents,
            credentials or prompts.
          </p>
          {pending.playwright && (
            <div className="pilot-preview-option">
              <label>
                <input
                  type="checkbox"
                  checked={previews}
                  onChange={e => {
                    if (e.nativeEvent.isTrusted) {
                      permit(e.target.checked);
                      permitPages(false);
                    }
                  }}
                />{' '}
                Offer read-only previews in Pilot
              </label>
              <p>
                For each approved preview, Playwright gets the public address
                and extracted text. The app uses the snapshot and screenshot
                tools. The server can keep copies in its output folder.
              </p>
              {previews && (
                <>
                  <label>
                    <input
                      type="checkbox"
                      checked={pages}
                      onChange={e => {
                        if (e.nativeEvent.isTrusted)
                          permitPages(e.target.checked);
                      }}
                    />{' '}
                    Also offer page views and register searches
                  </label>
                  <p>
                    Page views allow navigation and a click on the exact public
                    link you select. Playwright can also type and submit a
                    public search term in a single-field search. You review the
                    term and the exact address first. The server receives a copy
                    of the result with scripts, form controls and external
                    resources removed. Each use needs a new decision.
                  </p>
                </>
              )}
            </div>
          )}
          <footer>
            <Button disabled={busy} onClick={() => forget(pending.id)}>
              Cancel
            </Button>
            <Button
              disabled={busy}
              variant="primary"
              onClick={e => {
                if (!e.isTrusted) return;
                void run(async () => {
                  ask(undefined);
                  show(
                    await desktop<string[]>('mcp_connect', {
                      id: pending.id,
                      hash: pending.commandHash,
                      previews: !!pending.playwright && previews,
                      pages: !!pending.playwright && previews && pages,
                    }),
                  );
                });
              }}
            >
              {previews
                ? 'List tools and enable previews'
                : 'Start and list tools'}
            </Button>
          </footer>
        </Dialog>
      )}
    </section>
  );
}
