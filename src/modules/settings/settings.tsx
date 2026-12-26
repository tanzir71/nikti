import { settingsTabs as tabs, type SettingsTab as Tab } from '@/app/navigation';
import { useEffect, useState, type ReactNode } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import {
  AudioLines,
  Check,
  Cpu,
  Download,
  GlobeLock,
  HardDrive,
  ScanText,
  RefreshCw,
  ShieldCheck,
} from 'lucide-react';
import type { InferenceStatus } from '@contracts/index';
import { Feeds } from './feeds';
import { SourceDialog } from './source-dialog';
import { refreshSource, sourceRequest } from './source-refresh';
import { CallSettings } from './call-settings';
import { PilotSettings } from '@/modules/pilot/options';
import { TopBar } from '@/app/top-bar';
import { PRODUCT_NAME } from '@/brand';
import { MicrophoneLevel } from './microphone-level';
import {
  Button,
  DataTable,
  Dialog,
  IconButton,
  SegmentedControl,
  Toggle,
} from '@/ui';
import {
  downloadModelPack,
  type ModelDownloadProgress,
  getInferenceConfiguration,
  quickInferenceStatus,
  type InferenceConfiguration,
} from '@/lib/ipc';
import { useUiStore, type Theme } from '@/store/ui-store';
import {
  asChoices,
  chooseFolder,
  packs,
  readNetwork,
  saveNetwork,
  setPack,
  size,
  switchFolder,
  workspaceInfo,
  type Network,
  type NetworkSource,
  type RequestRow,
  type WorkspaceInfo,
  type WorkspaceUsage,
  type Choices,
} from './data';
import noticesText from '../../../THIRD-PARTY-NOTICES.md?raw';

type TextRecognition = {
  native: boolean;
  built: boolean;
  installed: boolean;
  selected: boolean;
  detail: string | null;
};
type Props = {
  request?: { tab: Tab };
  notices: number;
  onActivity: () => void;
  inference: InferenceStatus;
  sample: boolean;
  showModel: () => void;
  showSetup: () => void;
  showIdeas: () => void;
  onRefresh: () => void;
  onSources: () => void;
};
const clock = (at: number) => new Date(at * 1000).toLocaleTimeString('en-GB');
const date = (at: number) => new Date(at * 1000).toLocaleString('en-GB');
function backupDate(at: number) {
  const time = new Date(at * 1000);
  const day =
    time.toDateString() === new Date().toDateString()
      ? 'Today'
      : time.toLocaleDateString('en-GB', {
          day: 'numeric',
          month: 'short',
          year: 'numeric',
        });
  return (
    day +
    ' ' +
    time.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
  );
}
function sipSummary(row: RequestRow) {
  if (row.blocked) return row.reason + ' · blocked · ' + row.blocked;
  const status =
    row.status === 0
      ? ' · interrupted'
      : row.status
        ? ' · SIP ' + row.status
        : '';
  const elapsed = row.durationMs;
  if (elapsed == null) return row.reason + status;
  const seconds = Math.floor(elapsed / 1000);
  const duration =
    seconds < 1
      ? elapsed + ' ms'
      : Math.floor(seconds / 60) +
        'm ' +
        String(seconds % 60).padStart(2, '0') +
        's';
  return row.reason + ' · ' + duration + status;
}
const groupedSources = [
  { ids: ['sec_edgar'], label: 'Filings and XBRL facts' },
  { ids: ['gleif'], label: 'Legal entity records' },
  { ids: ['ecb_fx'], label: 'Reference exchange rates' },
  { ids: ['imf', 'worldbank'], label: 'Macro series' },
  { ids: ['ofac', 'un_sanctions'], label: 'Sanctions lists' },
  { ids: ['gdelt_doc'], label: 'News volume. Sends names.' },
] as const;
// A combined switch is truthful only when all of the sources agree.
// Split mixed groups so an enabled destination can never appear disabled.
function hostGroups(data: Network) {
  const rows: Array<{
    ids: string[];
    label: string;
    hosts: string;
    enabled: boolean;
  }> = [];
  for (const group of groupedSources) {
    const sources = data.sources.filter(s => group.ids.some(id => id === s.id));
    if (!sources.length) continue;
    if (
      sources.length === group.ids.length &&
      sources.every(s => s.enabled === sources[0].enabled)
    ) {
      rows.push({
        ids: [...group.ids],
        label: group.label,
        hosts: [...new Set(sources.flatMap(s => s.hosts))].join(', '),
        enabled: sources[0].enabled,
      });
    } else {
      for (const s of sources)
        rows.push({
          ids: [s.id],
          label: s.name,
          hosts: s.hosts.join(', '),
          enabled: s.enabled,
        });
    }
  }
  for (const s of data.sources) {
    if (s.enabled && !groupedSources.some(g => g.ids.some(id => s.id === id)))
      rows.push({
        ids: [s.id],
        label: s.name,
        hosts: s.hosts.join(', '),
        enabled: true,
      });
  }
  return rows;
}

function Card({
  title,
  icon,
  children,
}: {
  title: string;
  icon: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="device-card">
      <h2>
        {icon}
        {title}
      </h2>
      {children}
    </section>
  );
}

export function DeviceSettings({
  request,
  notices,
  onActivity,
  inference,
  sample,
  showModel,
  showSetup,
  showIdeas,
  onRefresh,
  onSources,
}: Props) {
  const [tab, select] = useState<Tab>(request?.tab ?? 'This device');
  useEffect(() => {
    if (request) {
      select(request.tab);
      notify('');
      fail('');
    }
  }, [request]);
  const [network, setNetwork] = useState<Network>();
  const [workspace, setWorkspace] = useState<WorkspaceInfo>();
  const [usage, setUsage] = useState<WorkspaceUsage>();
  const [storageRevision, refreshStorage] = useState(0);
  useEffect(() => {
    let live = true;
    setUsage(undefined);
    if (!sample)
      void invoke<WorkspaceUsage>('workspace_usage')
        .then(bytes => {
          if (live) setUsage(bytes);
        })
        .catch(() => {
          /* Retain the labelled database size when a folder is unreadable. */
        });
    return () => {
      live = false;
    };
  }, [sample, storageRevision]);
  const [model, setModel] = useState<InferenceConfiguration>();
  const [ocr, setOcr] = useState<TextRecognition>();
  const [transfer, setTransfer] = useState<ModelDownloadProgress>();
  const [speech, setSpeech] = useState<{
    engine: boolean;
    ready: boolean;
    speaking?: boolean;
    agentInstalled?: boolean;
    controlsInstalled?: boolean;
  }>();
  const [contact, ask] = useState<string>();
  const [fetching, setFetching] = useState<NetworkSource>();
  const [destination, choose] = useState('');
  const [address, server] = useState('');
  const [host, confirm] = useState('');
  const [error, fail] = useState('');
  const [note, notify] = useState('');
  const [schedule, askSchedule] = useState<boolean>();
  const [updateCheck, askUpdate] = useState(false);
  const [busy, wait] = useState(false);
  const [revision, reload] = useState(0);
  const theme = useUiStore(s => s.theme);
  const setTheme = useUiStore(s => s.setTheme);
  const quick = useUiStore(s => s.quickChecksEnabled);
  const setQuick = useUiStore(s => s.setQuickChecksEnabled);
  useEffect(() => {
    let active = true;
    void Promise.all([
      readNetwork(),
      workspaceInfo(),
      getInferenceConfiguration(),
      invoke<{
        engine: boolean;
        ready: boolean;
        speaking?: boolean;
        agentInstalled?: boolean;
        controlsInstalled?: boolean;
      }>('voice_status'),
      invoke<TextRecognition>('ocr_status'),
    ])
      .then(([n, w, m, v, recognition]) => {
        if (active) {
          setNetwork(n);
          setWorkspace(w);
          setModel(m);
          setSpeech(v);
          setOcr(recognition);
        }
      })
      .catch(e => {
        if (active) fail(String(e));
      });
    return () => {
      active = false;
    };
  }, [revision, inference.checkedAt, inference.model, inference.state]);
  async function run(action: () => Promise<unknown>) {
    if (busy) return;
    wait(true);
    fail('');
    notify('');
    try {
      await action();
      reload(n => n + 1);
      onRefresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function save(config: Choices) {
    if (sample || busy) return;
    if (config.sources.includes('sec_edgar') && !config.contact) {
      ask('');
      return;
    }
    void run(async () => {
      await saveNetwork(config);
      ask(undefined);
    });
  }
  function toggle(ids: readonly string[], enabled: boolean) {
    if (!network) return;
    const next = asChoices(network);
    next.sources = [
      ...next.sources.filter(id => !ids.includes(id)),
      ...(enabled ? ids : []),
    ];
    save(next);
  }
  function backup(exportAll: boolean) {
    void run(async () => {
      const path = await invoke<string | null>('workspace_backup', {
        export: exportAll,
      });
      if (path) notify('Saved a copy to ' + path);
    });
  }
  const space = (
    <Card title="Workspace" icon={<HardDrive />}>
      <code title={workspace?.path}>{workspace?.path}</code>
      <div>
        {usage ? 'Workspace storage' : 'Database files'}
        <span>
          {usage
            ? size(usage.total)
            : workspace
              ? size(workspace.databaseBytes)
              : '—'}
        </span>
      </div>
      <div>
        Last backup
        <span
          title={workspace?.backup ? date(Number(workspace.backup)) : undefined}
        >
          {workspace?.backup
            ? backupDate(Number(workspace.backup))
            : 'No backup yet'}
        </span>
      </div>
      <footer>
        <Button disabled={sample || busy} onClick={() => backup(false)}>
          Back up now
        </Button>
        <Button
          disabled={sample || busy}
          variant="ghost"
          onClick={() => backup(true)}
        >
          Export everything
        </Button>
      </footer>
    </Card>
  );
  const capability = (available: boolean, label = 'Yes') =>
    inference.state === 'ready' ? (
      <>
        {available ? label : 'No'}
        {available && <Check />}
      </>
    ) : (
      'Not checked'
    );
  const modelCard = (
    <Card title="Model" icon={<Cpu />}>
      <code title={model?.baseUrl ?? ''}>
        {model?.model
          ? [
              model.model,
              model.providerLabel,
              model.baseUrl
                ?.replace(/^https?:\/\//, '')
                .replace(/\/v1\/?$/, ''),
            ]
              .filter(Boolean)
              .join(' · ')
          : 'No model'}
      </code>
      <div>
        Context length
        <span>
          {inference.contextLength?.toLocaleString() ?? 'Unknown'}
          {inference.contextLength != null &&
            inference.contextLength >= 8192 && <Check />}
        </span>
      </div>
      <div>
        JSON schema output
        <span>{capability(inference.jsonSchemaAvailable)}</span>
      </div>
      <div>
        Tool calls
        <span>
          {capability(
            inference.toolCallingAvailable,
            inference.toolCallShape === 'openai'
              ? 'OpenAI shape'
              : inference.toolCallShape === 'xml'
                ? 'XML shape'
                : 'Yes',
          )}
        </span>
      </div>
      <small>
        {network &&
          network.withoutModel +
            ' of ' +
            network.skills +
            ' skills also run with no model at all.'}
      </small>
    </Card>
  );
  function packControls(
    kind: 'voice' | 'ocr' | 'agent_voice' | 'call_controls',
  ) {
    const speech = kind === 'voice';
    const agentVoice = kind === 'agent_voice';
    const controls = kind === 'call_controls';
    const title = controls
      ? 'Call controls'
      : agentVoice
        ? 'Speaking voice'
        : speech
          ? 'Speech recognition'
          : 'PP-OCR';
    const manifest = controls
      ? 'call-controls-pack.json'
      : agentVoice
        ? 'agent-voice-pack.json'
        : speech
          ? 'voice-pack.json'
          : 'pp-ocr-pack.json';
    const install = (remote: boolean) =>
      void run(async () => {
        try {
          const installed = remote
            ? await downloadModelPack(kind, setTransfer)
            : await invoke<boolean>(kind + '_install');
          if (installed) notify(title + ' installed.');
          else if (remote) notify('Installation cancelled.');
        } finally {
          setTransfer(undefined);
          refreshStorage(n => n + 1);
          reload(n => n + 1);
        }
      });
    return (
      <>
        <small>
          {controls
            ? 'Choose a trusted local folder with the English Zipformer keyword encoder, decoder, joiner, tokens and sha256.json.'
            : agentVoice
              ? 'Choose a trusted local folder containing Kokoro, the voice bank, tokens, eSpeak data, Smart Turn and sha256.json.'
              : speech
                ? 'Select a trusted local folder with the Whisper encoder, decoder, tokens, Silero VAD and sha256.json.'
                : 'Select a trusted local folder with det.onnx, rec.onnx, keys.txt and sha256.json.'}
        </small>
        <footer>
          <Button disabled={sample || busy} onClick={() => install(false)}>
            Choose model folder
          </Button>
          <Button
            disabled={sample || busy || !network?.started || network.offline}
            onClick={event => {
              if (event.isTrusted && document.hasFocus()) install(true);
            }}
          >
            Review download manifest
          </Button>
        </footer>
        <small>
          {sample
            ? 'Return to your workspace to install models.'
            : network?.offline
              ? 'Offline. You can still install models from a local folder.'
              : 'For a download, choose a trusted ' +
                manifest +
                '. Review the addresses, sizes and licences before connecting.'}
        </small>
      </>
    );
  }
  const voice = (
    <Card title="Voice" icon={<AudioLines />}>
      <div>
        Speech to text
        <span>
          {speech?.ready ? (
            <>
              Whisper, on device
              <Check />
            </>
          ) : speech?.engine ? (
            'Not installed'
          ) : (
            'Unavailable'
          )}
        </span>
      </div>
      <div>
        Voice detection
        <span>
          {speech?.ready ? (
            <>
              Silero, on device
              <Check />
            </>
          ) : speech?.engine ? (
            'Not installed'
          ) : (
            'Unavailable'
          )}
        </span>
      </div>
      <div>
        Speaking voice
        <span>
          {speech?.agentInstalled
            ? 'Kokoro · Installed'
            : speech?.speaking
              ? 'Not installed'
              : 'Unavailable'}
        </span>
      </div>
      {!speech ? (
        <small>Reading voice settings…</small>
      ) : !speech.engine ? (
        <small>This build supports typed notes only.</small>
      ) : speech.ready ? (
        <small>
          Speech recognition runs on this computer. Recordings stay in the
          workspace.
        </small>
      ) : tab === 'This device' ? (
        <small>
          Choose a local pack or review a download in{' '}
          <button className="device-link" onClick={() => select('Voice')}>
            Voice settings
          </button>
          .
        </small>
      ) : (
        packControls('voice')
      )}
    </Card>
  );
  const recognition = ocr && (
    <Card title="Text recognition" icon={<ScanText />}>
      <div>
        Scanned PDFs
        <span>
          {!ocr.selected && ocr.native
            ? 'Windows OCR'
            : ocr.installed && !ocr.detail
              ? 'PP-OCR · on device'
              : 'Unavailable'}
        </span>
      </div>
      <small>
        Scanned pages stay on this computer. Low-confidence text is excluded
        from evidence search.
      </small>
      {ocr.detail && <small>{ocr.detail}</small>}
      {ocr.built && !ocr.detail && !ocr.installed && packControls('ocr')}
      {ocr.native && (ocr.installed || ocr.selected) && (
        <Toggle
          label="Use PP-OCR for new scans"
          checked={ocr.selected}
          disabled={sample || busy || (!ocr.selected && !!ocr.detail)}
          onChange={usePack =>
            void run(() => invoke('ocr_select', { usePack }))
          }
        />
      )}
      {ocr.installed && (
        <small>
          Use OCR backfill to read a previously imported PDF that has no
          searchable text.
        </small>
      )}
    </Card>
  );
  const sources = network && (
    <div className="device-sources">
      {[
        ...packs,
        {
          name: 'Other sources',
          ids: network.sources
            .map(s => s.id)
            .filter(id => !packs.some(p => p.ids.includes(id))),
        },
      ].map((pack, i) => (
        <section key={pack.name}>
          <h2>
            {pack.name}
            {i === 3 && (
              <Toggle
                label="Enable pack"
                disabled={busy || sample}
                checked={network.saudi}
                onChange={v => save(setPack(asChoices(network), 3, v))}
              />
            )}
          </h2>
          {network.sources
            .filter(s => pack.ids.includes(s.id))
            .map(source => (
              <article key={source.id}>
                <div>
                  <strong>{source.name}</strong>
                  <p>
                    {sourceRequest(source.id).sends} · {source.license}
                  </p>
                  <small>
                    {source.hosts.join(', ')} ·{' '}
                    {source.fetched
                      ? 'Last fetched ' + date(source.fetched)
                      : 'No fetch recorded'}
                  </small>
                  {source.id === 'sec_edgar' && (
                    <Button
                      variant="ghost"
                      onClick={() => ask(network.contact ?? '')}
                    >
                      SEC contact
                    </Button>
                  )}
                </div>
                {sourceRequest(source.id).mode === 'local' ? (
                  <small>{sourceRequest(source.id).help}</small>
                ) : (
                  <Button
                    disabled={
                      busy ||
                      sample ||
                      !network.started ||
                      network.offline ||
                      !source.enabled
                    }
                    onClick={() => {
                      fail('');
                      setFetching(source);
                    }}
                  >
                    Fetch now
                  </Button>
                )}
                <Toggle
                  disabled={busy || sample}
                  hideLabel
                  checked={source.enabled}
                  label={source.name}
                  onChange={v => toggle([source.id], v)}
                />
              </article>
            ))}
        </section>
      ))}
      <Feeds
        feeds={network.feeds ?? []}
        offline={network.offline}
        sample={sample}
        reload={() => reload(n => n + 1)}
      />
      <Button onClick={onSources}>Browse datasets</Button>
    </div>
  );
  const net = network && (
    <section className="network-card">
      <header>
        <h2>
          <GlobeLock />
          Network
        </h2>
        <small>
          Only the hosts you switch on. Everything else is refused and logged.
        </small>
        <Toggle
          label="Offline mode"
          disabled={sample || busy}
          checked={network.offline || sample}
          onChange={offline => save({ ...asChoices(network), offline })}
        />
      </header>
      <div className="network-content">
        <div className="network-hosts">
          <p className="type-mono-meta">What may be contacted</p>
          {hostGroups(network).map(({ ids, label, hosts, enabled }) => (
            <div key={ids.join('/')}>
              <div>
                <code title={hosts}>{hosts}</code>
                <small>{label}</small>
              </div>
              <Toggle
                hideLabel
                label={label}
                disabled={sample || busy}
                checked={enabled}
                onChange={v => toggle(ids, v)}
              />
            </div>
          ))}
          {network.feeds
            ?.filter(f => f.enabled)
            .map(f => (
              <div key={f.id}>
                <div>
                  <code>{f.host}</code>
                  <small>{f.name} · uses a key</small>
                </div>
                <Button variant="ghost" onClick={() => select('Sources')}>
                  Manage
                </Button>
              </div>
            ))}
          {network.sip && !sample && (
            <div>
              <div>
                <code>{network.sip.host}</code>
                <small>
                  SIP carrier · {network.sip.enabled ? 'Allowed' : 'Off'} · Not
                  registered
                </small>
              </div>
              <Button variant="ghost" onClick={() => select('Calls')}>
                Manage
              </Button>
            </div>
          )}
          {network.models.map(host => (
            <div key={host}>
              <div>
                <code>{host}</code>
                <small>Approved public model</small>
              </div>
              <Toggle
                hideLabel
                label={host}
                disabled={sample || busy}
                checked
                onChange={() =>
                  void run(() =>
                    invoke('model_host', {
                      address: 'https://' + host,
                      confirmation: '',
                      enabled: false,
                    }),
                  )
                }
              />
            </div>
          ))}
        </div>
        <div className="network-history">
          <table>
            <thead>
              <tr>
                {['Time', 'Host', 'Why', 'Sent', 'Received'].map(t => (
                  <th key={t}>{t}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {network.log.map((row, i) => (
                <tr
                  key={i}
                  data-sip={row.kind === 'sip'}
                  data-blocked={
                    !!row.blocked ||
                    row.status === 0 ||
                    (row.kind === 'sip' && (row.status ?? 0) >= 300)
                  }
                >
                  <td>{clock(row.at)}</td>
                  <td title={row.host}>{row.host}</td>
                  <td title={row.kind === 'sip' ? sipSummary(row) : row.reason}>
                    {row.kind === 'sip'
                      ? sipSummary(row)
                      : row.blocked
                        ? 'Blocked · ' + row.blocked
                        : row.status === 0
                          ? 'Connection failed'
                          : row.kind === 'model'
                            ? row.reason +
                              ' · ' +
                              (row.tier === 'loopback'
                                ? 'stays on this device'
                                : row.tier === 'private'
                                  ? 'private network'
                                  : row.tier)
                            : (network.sources.find(s => s.id === row.reason)
                                ?.name ?? row.reason)}
                  </td>
                  <td>
                    {row.kind === 'external' || row.kind === 'sip'
                      ? '—'
                      : size(row.sent)}
                  </td>
                  <td>
                    {row.kind === 'external' || row.kind === 'sip'
                      ? '—'
                      : size(row.received)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          {!network.log.length && <p>No requests recorded.</p>}
          <footer>
            {network.started && network.private ? (
              <span>
                <ShieldCheck />
                No request today carried a document, a prompt or your holdings.
              </span>
            ) : network.destinations?.length ? (
              <details className="network-disclosure">
                <summary>Other destinations used today</summary>
                <ul>
                  {network.destinations.map(
                    ({ host, kind, tier, reason, count }) => (
                      <li key={[host, kind, tier, reason].join('/')}>
                        <strong>{host}</strong>
                        {' · '}
                        {kind === 'model' && reason === 'Model call'
                          ? 'Model prompts and supplied context'
                          : kind === 'model'
                            ? 'Model capability check'
                            : kind === 'sip'
                              ? reason === 'Line registration'
                                ? 'Registration with your carrier'
                                : 'Call signalling and any connected audio'
                              : kind === 'mcp'
                                ? 'External tool discovery. The server manages its own network access.'
                                : kind === 'pilot'
                                  ? 'Approved page or document address'
                                  : kind === 'external' &&
                                      reason === 'Open email draft'
                                    ? 'Recipient passed to your mail application'
                                    : kind === 'external'
                                      ? 'Address passed to your browser'
                                      : reason}
                        {count > 1 && ' × ' + count}
                      </li>
                    ),
                  )}
                </ul>
              </details>
            ) : (
              <span>
                Review request destinations before sharing information.
              </span>
            )}
            <Button
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const p = await invoke<string | null>('save_network_log');
                  if (p) notify('Log saved to ' + p);
                })
              }
            >
              <Download />
              Save log
            </Button>
          </footer>
        </div>
      </div>
    </section>
  );
  return (
    <>
      <TopBar
        title="Settings"
        meta="No account · No sign-in"
        notices={notices}
        onActivity={onActivity}
      >
        {tab !== 'This device' && (
          <IconButton
            label="Refresh device details"
            onClick={() => {
              reload(n => n + 1);
              refreshStorage(n => n + 1);
            }}
          >
            <RefreshCw />
          </IconButton>
        )}
      </TopBar>
      <div className="device-settings">
        <nav aria-label="Settings">
          {tabs.map(t => (
            <button
              key={t}
              aria-current={t === tab ? 'page' : undefined}
              onClick={() => {
                if (t === 'This device') {
                  reload(n => n + 1);
                  refreshStorage(n => n + 1);
                }
                select(t);
                notify('');
                fail('');
              }}
            >
              {t}
            </button>
          ))}
        </nav>
        <div className="device-page" key={tab}>
          {transfer && (
            <section className="device-card" aria-label="Model installation">
              <div>
                {transfer.received === transfer.total
                  ? 'Checking models'
                  : transfer.file}
                <span>
                  {size(transfer.received)} / {size(transfer.total)}
                </span>
              </div>
              <progress
                aria-label="Model download"
                max={transfer.total}
                value={transfer.received}
              />
              {transfer.received < transfer.total && (
                <footer>
                  <Button
                    onClick={() =>
                      void invoke('cancel_model_download').catch(e =>
                        fail(String(e)),
                      )
                    }
                  >
                    Cancel download
                  </Button>
                </footer>
              )}
            </section>
          )}
          {(error || note) && (
            <p role={error ? 'alert' : 'status'}>{error || note}</p>
          )}
          {tab === 'This device' && (
            <>
              <div className="device-cards">
                {space}
                {modelCard}
                {voice}
              </div>
              {net}
            </>
          )}
          {tab === 'Network' && (
            <>
              {net}
              <section className="device-card">
                <h2>Allow a public model host</h2>
                <p>
                  Requests to this host leave your network. Portfolio membership
                  stays blocked. Confirm the host before connecting.
                </p>
                <input
                  value={address}
                  aria-label="Public model URL"
                  placeholder="https://models.example.org/v1"
                  onChange={e => server(e.target.value)}
                />
                <input
                  value={host}
                  aria-label="Type the host name"
                  placeholder="Type the host name"
                  onChange={e => confirm(e.target.value)}
                />
                <footer>
                  <Button
                    disabled={!host || sample || busy}
                    onClick={() =>
                      void run(async () => {
                        await invoke('model_host', {
                          address,
                          confirmation: host,
                          enabled: true,
                        });
                        confirm('');
                        notify('Host allowed. Choose the model in Models.');
                      })
                    }
                  >
                    Allow host
                  </Button>
                </footer>
              </section>
            </>
          )}
          {tab === 'Models' && (
            <>
              {modelCard}
              {recognition}
              <section className="device-card">
                <h2>Model configuration</h2>
                <p>
                  {sample
                    ? 'The sample runs without a model.'
                    : network?.offline
                      ? 'Online connections and model checks are disabled.'
                      : inference.message}
                </p>
                {inference.contextLength != null &&
                  inference.contextLength < 8192 && (
                    <p role="alert">
                      Increase the model context to at least 8,192 tokens for
                      longer documents.
                    </p>
                  )}
                <footer>
                  <Button
                    onClick={showModel}
                    disabled={sample || busy || !network || network.offline}
                  >
                    Configure model
                  </Button>
                  <Button
                    onClick={() => void run(() => quickInferenceStatus(true))}
                    disabled={
                      sample ||
                      busy ||
                      !network ||
                      network.offline ||
                      !model?.model
                    }
                  >
                    Check again
                  </Button>
                  <Button
                    disabled={busy || sample || model?.managed}
                    onClick={() => void run(() => invoke('disable_model'))}
                  >
                    No model
                  </Button>
                </footer>
                <Toggle
                  label="Run quick checks"
                  checked={quick}
                  onChange={setQuick}
                />
                {network && (
                  <DataTable
                    columns={['Capabilities', 'Available work', 'Skills']}
                    rows={[
                      {
                        Capabilities: 'No model required',
                        'Available work':
                          'Search, checks, calculations, tables and reports',
                        Skills: network.withoutModel,
                      },
                      {
                        Capabilities: 'Model required',
                        'Available work':
                          'Drafting, extraction and interpretation',
                        Skills: network.skills - network.withoutModel,
                      },
                    ]}
                  />
                )}
                {!!network?.models.length && (
                  <small>
                    Approved public hosts · {network.models.join(', ')}. Choose
                    Another address in Configure model to connect.
                  </small>
                )}
              </section>
            </>
          )}
          {tab === 'Voice' && (
            <>
              {voice}
              <Card title="Speaking and turn detection" icon={<AudioLines />}>
                <div>
                  Kokoro
                  <span>
                    {speech?.agentInstalled ? 'Installed' : 'Synthetic voice'}
                  </span>
                </div>
                <div>
                  Smart Turn v3
                  <span>
                    {speech?.agentInstalled ? 'Installed' : 'End of turn'}
                  </span>
                </div>
                <small>
                  Optional for agent calls. Listen and note-taking work without
                  these models. No voice cloning.
                </small>
                {!speech?.speaking ? (
                  <small>
                    Requires a build with agent voice support and the packaged
                    local runtime.
                  </small>
                ) : speech.agentInstalled ? (
                  <small>
                    Runs on this device. Installing models does not connect a
                    phone line.
                  </small>
                ) : (
                  packControls('agent_voice')
                )}
              </Card>
              <Card title="Call controls" icon={<AudioLines />}>
                <div>
                  English keyword detection
                  <span>
                    {speech?.controlsInstalled ? 'Installed' : 'Optional'}
                  </span>
                </div>
                <small>
                  Checks for consent and requests to stop on this device. It can
                  listen for these phrases without creating a transcript.
                </small>
                {!speech?.speaking ? (
                  <small>
                    Requires agent voice support and the local runtime.
                  </small>
                ) : (
                  !speech.controlsInstalled && packControls('call_controls')
                )}
                <small>Experimental. Live calling is unavailable.</small>
              </Card>
              <MicrophoneLevel disabled={busy || sample} />
            </>
          )}
          {tab === 'Sources' && sources}
          {tab === 'Workspace and backup' && (
            <>
              {space}
              {usage && (
                <Card title="Storage on this device" icon={<HardDrive />}>
                  <div>
                    Databases and indexes<span>{size(usage.database)}</span>
                  </div>
                  <div>
                    Documents and reports<span>{size(usage.documents)}</span>
                  </div>
                  <div>
                    Calls, transcripts and recordings
                    <span>{size(usage.calls)}</span>
                  </div>
                  <div>
                    Local models<span>{size(usage.models)}</span>
                  </div>
                  <div>
                    Sample workspace<span>{size(usage.sample)}</span>
                  </div>
                  <small>
                    File sizes exclude linked folders and files outside this
                    workspace.
                  </small>
                </Card>
              )}
              <section className="device-card">
                <h2>Workspace folder</h2>
                <p>
                  Choose an empty folder. On restart the app copies your data,
                  including the SQLite databases, before switching. The original
                  folder is kept.
                </p>
                <footer>
                  <Button
                    disabled={sample || busy}
                    onClick={() =>
                      void run(async () => {
                        const folder = await chooseFolder();
                        if (folder) choose(folder);
                      })
                    }
                  >
                    Choose folder
                  </Button>
                  {destination && (
                    <Button
                      variant="primary"
                      onClick={() => void run(() => switchFolder(destination))}
                    >
                      Copy and restart
                    </Button>
                  )}
                </footer>
                {destination && <code>{destination}</code>}
                <Button disabled={sample} onClick={showSetup}>
                  Review setup
                </Button>
              </section>
              <section className="device-card">
                <h2>Scheduled work</h2>
                <Toggle
                  label={
                    'Run scheduled work when ' + PRODUCT_NAME + ' is closed'
                  }
                  checked={!!workspace?.scheduled}
                  disabled={sample || busy || !workspace}
                  onChange={askSchedule}
                />
                <p>
                  Check for due sweeps and workflows once a minute while you’re
                  signed in to this computer. Calls and downloads still wait for
                  approval.
                </p>
              </section>
              {schedule !== undefined && (
                <Dialog
                  title={
                    schedule
                      ? 'Enable scheduled work?'
                      : 'Remove scheduled work?'
                  }
                  onClose={() => askSchedule(undefined)}
                >
                  <p>
                    {schedule
                      ? 'Add a timer for your operating system user. It runs the installed application without opening a window.'
                      : 'Remove the timer. Scheduled work can still run while the app is open.'}
                  </p>
                  <footer>
                    <Button onClick={() => askSchedule(undefined)}>
                      Cancel
                    </Button>
                    <Button
                      variant="primary"
                      onClick={e => {
                        if (!e.isTrusted) return;
                        void run(() =>
                          invoke('schedule_work', { on: schedule }),
                        );
                        askSchedule(undefined);
                      }}
                    >
                      {schedule ? 'Enable' : 'Remove'}
                    </Button>
                  </footer>
                </Dialog>
              )}
            </>
          )}
          {tab === 'Appearance' && (
            <section className="device-card">
              <h2>Appearance</h2>
              <div>
                Theme
                <SegmentedControl<Theme>
                  label="Theme"
                  value={theme}
                  onChange={setTheme}
                  options={[
                    { value: 'light', label: 'Light' },
                    { value: 'dark', label: 'Dark' },
                    { value: 'system', label: 'System' },
                  ]}
                />
              </div>
              <div>
                Density<span>Standard</span>
              </div>
              <footer>
                <Button onClick={showIdeas}>Desk suggestions</Button>
              </footer>
            </section>
          )}
          {tab === 'About and licences' && (
            <section className="device-card">
              <h2>
                {PRODUCT_NAME} · {workspace?.version}
              </h2>
              <p>Update checks run only when you request one.</p>
              <footer>
                <Button
                  disabled={sample || busy || !network || network.offline}
                  onClick={() => askUpdate(true)}
                >
                  Check for updates
                </Button>
              </footer>
              {updateCheck && (
                <Dialog
                  title="Check for updates?"
                  onClose={() => askUpdate(false)}
                >
                  <p>
                    Contact api.github.com once to read the latest public
                    release tag. No files will be installed.
                  </p>
                  <footer>
                    <Button onClick={() => askUpdate(false)}>Cancel</Button>
                    <Button
                      variant="primary"
                      onClick={event => {
                        if (!event.isTrusted) return;
                        askUpdate(false);
                        void run(async () =>
                          notify(
                            await invoke<string>('check_for_updates', {
                              confirmed: true,
                            }),
                          ),
                        );
                      }}
                    >
                      Check once
                    </Button>
                  </footer>
                </Dialog>
              )}
              <pre>{noticesText}</pre>
            </section>
          )}
          {tab === 'Pilot' && <PilotSettings sample={sample} />}
          {tab === 'Calls' && (
            <CallSettings
              sample={sample}
              network={network}
              onLineChanged={() => reload(n => n + 1)}
            />
          )}
        </div>
      </div>
      {contact !== undefined && (
        <Dialog
          title="Contact for Company filings"
          onClose={() => ask(undefined)}
        >
          <p>
            The SEC requires a contact address in the User-Agent header. It
            stays in this workspace and goes only to sec.gov.
          </p>
          <form
            className="workflow-fields"
            onSubmit={e => {
              e.preventDefault();
              if (network)
                save({
                  ...asChoices(network),
                  contact,
                  sources: [
                    ...new Set([...asChoices(network).sources, 'sec_edgar']),
                  ],
                });
            }}
          >
            <input
              type="email"
              required
              aria-label="SEC contact"
              value={contact}
              onChange={e => ask(e.target.value)}
            />
            {error && <p role="alert">{error}</p>}
            <Button type="submit" variant="primary" disabled={sample || busy}>
              Save and enable
            </Button>
          </form>
        </Dialog>
      )}
      {fetching && (
        <SourceDialog
          source={fetching}
          busy={busy}
          error={error}
          disabled={
            sample ||
            !network?.started ||
            network.offline ||
            !network.sources.some(s => s.id === fetching.id && s.enabled)
          }
          close={() => {
            fail('');
            setFetching(undefined);
          }}
          submit={(fields, requestId) =>
            run(async () => {
              try {
                const message = await refreshSource(
                  fetching.id,
                  fields,
                  requestId,
                );
                notify(fetching.name + ' · ' + message);
                setFetching(undefined);
              } catch (cause) {
                // A failed or partial fetch can also change the request log.
                reload(n => n + 1);
                throw cause;
              }
            })
          }
        />
      )}
    </>
  );
}
