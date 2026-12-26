import {
  SheetApproval,
  SheetRequest,
  SheetPreview,
  type RangeImage,
  type ExcelSelection,
} from './sheet';
import { SavedPreview, type BrowserPreview } from './browser-preview';
import { EarlierFiling, type Comparison } from './filing-comparison';
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type MouseEvent,
} from 'react';
import { createPortal } from 'react-dom';
import { desktop as invoke, isDesktopRuntime } from '@/lib/ipc';
import { listen } from '@tauri-apps/api/event';
import {
  ArrowLeft,
  Check,
  CircleCheck,
  CircleDashed,
  AppWindow,
  PanelsTopLeft,
  Hand,
  Mic,
  Pause,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import { BrandMark, Button, IconButton } from '@/ui';
import { options, Permissions, type Options } from './options';
import { useStatusSpeech } from './status-speech';
import { dictate } from './dictate';
import {
  FilingPreview,
  FilingChoices,
  type FilingHint,
  filingTitle,
  linkSummary,
  type FilingLink,
} from './filing-preview';

type Job = {
  id: string;
  goal: string;
  url: string;
  phase:
    | 'read'
    | 'choose'
    | 'download'
    | 'working'
    | 'done'
    | 'paused'
    | 'stopped'
    | 'blocked';
  plan: string[];
  comparisonRequested?: boolean;
  allowed: boolean;
  selected: string | null;
  failures: number;
  lastFailure?: string | null;
  events: { action: string; result: string }[];
  result?: {
    browserPreview?: BrowserPreview;
    links?: FilingLink[];
    suggestion?: FilingHint | null;
    rows?: string[];
    source?: string;
    heading?: string | null;
    sourceHash?: string;
    sheet?: ExcelSelection;
    search?: { action: string; name: string } | null;
    pendingTerm?: string;
    trail?: { source: string }[];
    limited?: boolean;
    tableEvidence?: { partial: boolean; excel?: { preview?: RangeImage } };
    documentId?: string;
  };
};
function releasesShortcut(event: KeyboardEvent) {
  return ['j', 'control', 'meta'].includes(event.key.toLowerCase());
}

const terminal = (job: Job) =>
  ['stopped', 'blocked', 'done'].includes(job.phase);

export function Pilot({
  settings,
  refresh,
  openDocument,
}: {
  settings: () => void;
  refresh: () => void;
  openDocument: (id: string, page?: number) => void;
}) {
  const [show, open] = useState(false);
  const routes = useRef({ refresh, settings, openDocument });
  useEffect(() => {
    routes.current = { refresh, settings, openDocument };
  }, [refresh, settings, openDocument]);
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let mounted = true;
    const subscription = listen<{
      target: string;
      document?: string;
      page?: number | null;
    }>('pilot-window', ({ payload }) => {
      if (!mounted) return;
      switch (payload.target) {
        case 'dock':
          open(true);
          break;
        case 'library':
          if (payload.document)
            routes.current.openDocument(
              payload.document,
              payload.page ?? undefined,
            );
          break;
        case 'settings':
          routes.current.settings();
          break;
        case 'closed':
        case 'refresh':
          routes.current.refresh();
          break;
      }
    }).catch(() => undefined);
    return () => {
      mounted = false;
      void subscription.then(remove => remove?.());
    };
  }, []);
  const openingPress = useRef<number | null>(null);
  const close = useCallback(() => {
    openingPress.current = null;
    open(false);
  }, []);
  useEffect(() => {
    const release = () => {
      openingPress.current = null;
    };
    const keyUp = (event: KeyboardEvent) => {
      if (releasesShortcut(event)) release();
    };
    const toggle = () => {
      release();
      open(v => !v);
    };
    const key = (e: KeyboardEvent) => {
      if (
        e.isTrusted &&
        !e.repeat &&
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === 'j' &&
        !show &&
        !document.querySelector('dialog[open]')
      ) {
        e.preventDefault();
        openingPress.current = performance.now();
        open(true);
      }
    };
    window.addEventListener('keyup', keyUp, true);
    window.addEventListener('blur', release);
    document.addEventListener('visibilitychange', release);
    window.addEventListener('pilot-toggle', toggle);
    window.addEventListener('pilot-reset', close);
    window.addEventListener('keydown', key);
    return () => {
      window.removeEventListener('pilot-toggle', toggle);
      window.removeEventListener('pilot-reset', close);
      window.removeEventListener('keyup', keyUp, true);
      window.removeEventListener('blur', release);
      document.removeEventListener('visibilitychange', release);
      window.removeEventListener('keydown', key);
    };
  }, [show, close]);
  return show
    ? createPortal(
        <PilotPanel
          openingPress={openingPress}
          close={close}
          settings={settings}
          refresh={refresh}
          openDocument={openDocument}
        />,
        document.body,
      )
    : null;
}

export function PilotPanel({
  openingPress,
  dock,
  close,
  settings,
  refresh,
  openDocument,
}: {
  openingPress: { current: number | null };
  dock?: () => void;
  close: () => void;
  settings: () => void;
  refresh: () => void;
  openDocument: (id: string, page?: number) => void;
}) {
  const [config, set] = useState<Options>();
  const [voice, enable] = useState(false);
  const [listening, speak] = useState(false);
  const [goal, enter] = useState('');
  const [url, address] = useState('');
  const [mode, setMode] = useState('auto');
  const workbook =
    !!config?.excel && /\b(excel|spreadsheet|workbook|xlsx)\b/i.test(goal);
  const suggest = mode === 'suggest' && !!config?.canPlan;
  const [job, update] = useState<Job>();
  const [comparison, setComparison] = useState<Comparison>();
  const [excelMode, chooseExcel] = useState(false);
  const sheet = job?.result?.sheet;
  const excel = !!config?.excel && excelMode && !job;
  const [previewId, selectPreview] = useState('');
  const [query, typeQuery] = useState('');
  const [linkFilter, filterLinks] = useState('');
  const searching = job?.phase === 'read' && !!job.result?.pendingTerm;
  const canSearch = config?.previews?.some(p => p.canReadPage);
  const previewChoices = (config?.previews ?? [])
    .flatMap(({ id, commandHash, canReadPage }) => {
      const base = { id, commandHash };
      return [
        { ...base, page: false },
        ...(canReadPage ? [{ ...base, page: true }] : []),
      ];
    })
    .filter(p => !searching || p.page);
  const previewKey = (p: (typeof previewChoices)[number]) =>
    p.id + (p.page ? '/page' : '/extract');
  const preview = previewChoices.find(p => previewKey(p) === previewId);
  const [queued, queue] = useState<string>();
  const [busy, wait] = useState(false);
  const [error, fail] = useState('');
  const [muted, mute] = useState(false);
  const spoken = Boolean(config?.enabled && config.spoken && config.canSpeak);
  const speechFailure = useStatusSpeech(
    spoken && !muted && !busy && !listening,
    job?.id,
    job?.phase === 'done' && job.comparisonRequested && !comparison
      ? undefined
      : job?.phase,
  );
  const mic = useRef<AbortController | null>(null);
  const panel = useRef<HTMLElement>(null);
  const latest = useRef<Job | undefined>(undefined);
  const lastEsc = useRef(0);
  const mounted = useRef(false);
  useEffect(() => {
    latest.current = job;
  }, [job]);
  useEffect(() => {
    mounted.current = true;
    panel.current?.focus();
    const unlisten = isDesktopRuntime()
      ? listen<{ id: string; phase: 'paused' | 'stopped' }>(
          'pilot-handback',
          ({ payload }) => {
            const active = latest.current;
            if (
              !mounted.current ||
              !active ||
              active.id !== payload.id ||
              terminal(active)
            )
              return;
            if (payload.phase === 'stopped') close();
            if (payload.phase === 'paused')
              update({ ...active, phase: 'paused' });
          },
        ).catch(() => undefined)
      : undefined;
    let current = true;
    void options()
      .then(next => {
        if (!current) return;
        if (next.floating && !dock) {
          void invoke('pilot_float')
            .then(close)
            .catch(e => fail(String(e)));
          return;
        }
        set(next);
        if (next.enabled)
          void invoke<{ ready: boolean }>('voice_status')
            .then(s => enable(s.ready))
            .catch(() => {});
      })
      .catch(e => fail(String(e)));
    return () => {
      current = false;
      mounted.current = false;
      if (unlisten) void unlisten.then(remove => remove?.());
      mic.current?.abort('cancel');
      const active = latest.current;
      if (active && !terminal(active))
        void invoke('pilot_pause', { id: active.id, stop: true }).catch(
          () => {},
        );
    };
  }, [close, dock]);
  const start = useCallback(() => {
    if (
      !voice ||
      job ||
      excel ||
      mic.current ||
      busy ||
      !document.hasFocus() ||
      document.hidden ||
      document.querySelector('dialog[open]')
    )
      return;
    openingPress.current = null;
    const controller = (mic.current = new AbortController());
    speak(true);
    fail('');
    void dictate(controller.signal)
      .then(text => {
        if (
          text &&
          mounted.current &&
          controller.signal.reason !== 'cancel' &&
          document.hasFocus()
        ) {
          queue(undefined);
          enter(text);
        }
      })
      .catch(e => fail(String(e)))
      .finally(() => {
        mic.current = null;
        speak(false);
      });
  }, [voice, job, busy, excel, openingPress]);
  useEffect(() => {
    // A tap just opens the panel. Check again after loading voice status:
    // a release before the model is ready must never start the microphone.
    const started = openingPress.current;
    if (started === null || !voice) return;
    const timer = window.setTimeout(
      () => {
        if (openingPress.current === started) {
          openingPress.current = null;
          start();
        }
      },
      Math.max(0, 350 - (performance.now() - started)),
    );
    return () => window.clearTimeout(timer);
  }, [openingPress, start, voice]);
  const pause = useCallback(
    (stop = false) => {
      mic.current?.abort('cancel');
      const current = latest.current;
      if (!current || terminal(current)) {
        if (stop) close();
        return;
      }
      void invoke<Job>('pilot_pause', { id: current.id, stop })
        .then(next => {
          if (stop) close();
          else update(next);
        })
        .catch(e => fail(String(e)));
    },
    [close],
  );
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (!e.isTrusted) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        if (e.repeat) return;
        const now = Date.now();
        pause(!job || terminal(job) || now - lastEsc.current < 1200);
        lastEsc.current = now;
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'j') {
        e.preventDefault();
        if (!e.repeat) start();
      } else if (busy && job) pause();
    }
    const up = (e: KeyboardEvent) => {
      if (releasesShortcut(e)) mic.current?.abort('release');
    };
    const outside = () => {
      mic.current?.abort('cancel');
      if (busy && job) pause();
    };
    window.addEventListener('keydown', key, true);
    window.addEventListener('keyup', up, true);
    document.addEventListener('visibilitychange', outside);
    window.addEventListener('blur', outside);
    if (busy && job && (job.phase === 'download' || job.phase === 'read'))
      window.addEventListener('pointermove', outside, { once: true });
    return () => {
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('keyup', up, true);
      document.removeEventListener('visibilitychange', outside);
      window.removeEventListener('blur', outside);
      window.removeEventListener('pointermove', outside);
    };
  }, [pause, start, busy, job]);
  async function run(name: string, args: Record<string, unknown>) {
    if (busy) return;
    wait(true);
    fail('');
    try {
      const next = await invoke<Job>(name, args);
      selectPreview('');
      typeQuery('');
      filterLinks('');
      if (!mounted.current) {
        if (!terminal(next))
          await invoke('pilot_pause', { id: next.id, stop: true });
        return;
      }
      latest.current = next;
      update(next);
      queue(undefined);
      if (next.phase === 'done') refresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  async function compareFilings(args: Record<string, string>) {
    if (
      busy ||
      job?.phase !== 'done' ||
      job.id !== args.id ||
      !job.comparisonRequested
    )
      return;
    wait(true);
    fail('');
    try {
      const result = await invoke<Comparison>('pilot_compare_filings', args);
      if (!mounted.current || latest.current?.id !== args.id) return;
      setComparison(result);
      update(
        current =>
          current && {
            ...current,
            events: [
              ...current.events,
              { action: 'compare filings', result: result.summary },
            ],
          },
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function approve(
    e: MouseEvent<HTMLButtonElement>,
    decision: 'once' | 'always' | 'deny',
  ) {
    if (
      !e.isTrusted ||
      !document.hasFocus() ||
      !panel.current?.contains(e.currentTarget) ||
      !job
    )
      return;
    if (
      !source ||
      (sheet && decision === 'always') ||
      (searching &&
        decision !== 'deny' &&
        (decision !== 'once' || !preview?.page))
    )
      return;
    selectPreview('');
    void run('pilot_decide', {
      id: job.id,
      ...(sheet && { dark: document.documentElement.dataset.theme === 'dark' }),
      action: job.phase,
      reviewedUrl: source,
      preview:
        !sheet && job.phase === 'read' && decision === 'once'
          ? (preview ?? null)
          : null,
      decision,
    });
  }
  const file = job?.phase === 'download';
  const source = file ? job?.selected : job?.url;
  const links = job?.result?.links;
  const from = job?.result?.source ?? job?.url;
  const following = job?.phase === 'read' && (searching || !!links?.length);
  const reviewing = file || following;
  const chosen = reviewing
    ? links?.find(link => link.url === source)
    : undefined;
  const crossSite = !!(
    reviewing &&
    source &&
    from &&
    new URL(source).hostname !== new URL(from).hostname
  );
  const canGoBack =
    !!links &&
    (reviewing || (job?.phase === 'choose' && !!job.result?.trail?.length));
  function chooseLink(index: number) {
    const link = links?.[index];
    if (job?.phase === 'choose' && link)
      void run('pilot_choice', { id: job.id, index, reviewedUrl: link.url });
  }
  const choosingEarlier =
    job?.phase === 'done' && job.comparisonRequested && !comparison;
  const stage = !job
    ? 0
    : job.phase === 'done'
      ? job.plan.length - (choosingEarlier ? 1 : 0)
      : job.phase === 'choose' || following
        ? 1
        : file
          ? job.plan.length - (job.comparisonRequested ? 3 : 2)
          : 0;
  const watching = job && !terminal(job) && job.phase !== 'paused';
  const movable =
    config?.enabled &&
    !job &&
    !busy &&
    !listening &&
    !goal &&
    !url &&
    !excel &&
    !queued &&
    !previewId;
  function movePanel(event: MouseEvent<HTMLButtonElement>) {
    if (!movable || !event.isTrusted || !document.hasFocus()) return;
    if (dock) {
      dock();
      return;
    }
    wait(true);
    fail('');
    void invoke('pilot_float')
      .then(close)
      .catch(e => {
        if (mounted.current) {
          fail(String(e));
          wait(false);
        }
      });
  }
  const state = listening
    ? 'Listening'
    : busy
      ? 'Working'
      : job?.phase === 'paused'
        ? 'Paused'
        : choosingEarlier
          ? 'Waiting for you'
          : job && terminal(job)
            ? job.phase === 'done'
              ? 'Done'
              : 'Stopped'
            : config?.enabled
              ? 'Waiting for you'
              : 'Experimental';
  return (
    <>
      {job &&
        !searching &&
        (reviewing || job.phase === 'choose') &&
        !!links?.length && (
          <FilingPreview
            source={from ?? job.url}
            heading={job.result?.heading}
            links={links}
            limited={job.result?.limited}
            selected={reviewing ? (source ?? null) : null}
            filter={linkFilter}
            hint={job.result?.suggestion}
            busy={busy}
            choose={chooseLink}
          />
        )}
      <aside
        ref={panel}
        className="pilot-panel"
        data-floating={Boolean(dock)}
        role="dialog"
        aria-label="Pilot"
        tabIndex={-1}
      >
        <header data-tauri-drag-region={dock ? '' : undefined}>
          <BrandMark />
          <h2 data-tauri-drag-region={dock ? '' : undefined}>Pilot</h2>
          <span
            aria-live="polite"
            role="status"
            data-tauri-drag-region={dock ? '' : undefined}
          >
            {state}
          </span>
          <kbd>Esc Esc</kbd>
          <small>stops</small>
          {movable && isDesktopRuntime() && (
            <IconButton
              label={
                dock
                  ? 'Return Pilot to the app'
                  : 'Float Pilot above other windows'
              }
              onClick={movePanel}
            >
              {dock ? <PanelsTopLeft /> : <AppWindow />}
            </IconButton>
          )}
          {watching && (
            <IconButton label="Pause Pilot" onClick={() => pause()}>
              <Pause />
            </IconButton>
          )}
          <IconButton label="Close Pilot" onClick={() => pause(true)}>
            <X />
          </IconButton>
        </header>
        <div className="pilot-body">
          {error && <p role="alert">{error}</p>}
          {speechFailure && <p role="status">{speechFailure}</p>}
          {config && !config.enabled && (
            <>
              <h2>Gather evidence with Pilot</h2>
              <p>
                Type a request to read a public table or save a filing to your
                Library. You approve each download. Pilot is off.
              </p>
              <Button
                onClick={() => {
                  if (!dock) close();
                  settings();
                }}
              >
                Open Pilot settings
              </Button>
            </>
          )}
          {config?.enabled && !job && (
            <>
              {config.excel && (
                <div
                  className="pilot-input-mode"
                  role="group"
                  aria-label="Retrieval source"
                >
                  <Button
                    aria-pressed={!excel}
                    disabled={busy || listening}
                    onClick={() => {
                      chooseExcel(false);
                      fail('');
                    }}
                  >
                    Public page
                  </Button>
                  <Button
                    aria-pressed={excel}
                    disabled={busy || listening}
                    onClick={() => {
                      chooseExcel(true);
                      queue(undefined);
                      fail('');
                    }}
                  >
                    Excel range
                  </Button>
                </div>
              )}
              {excel ? (
                <SheetRequest
                  busy={busy}
                  plan={selection =>
                    void run('pilot_sheet_plan', { selection })
                  }
                />
              ) : (
                <>
                  {config.queue.map(q => (
                    <Button
                      key={q.id}
                      disabled={busy || listening}
                      onClick={() => {
                        enter(q.goal);
                        setMode('auto');
                        queue(q.id);
                      }}
                    >
                      {q.goal}
                    </Button>
                  ))}
                  <form
                    onSubmit={e => {
                      e.preventDefault();
                      if (busy || listening) return;
                      if (workbook) {
                        chooseExcel(true);
                        queue(undefined);
                        fail('');
                        return;
                      }
                      void run('pilot_plan', {
                        goal,
                        url,
                        mode: mode === 'suggest' && !suggest ? 'auto' : mode,
                        queued: queued ?? null,
                      });
                    }}
                  >
                    <label>
                      What should Pilot retrieve?
                      <textarea
                        required
                        maxLength={1200}
                        readOnly={listening || busy}
                        value={goal}
                        onChange={e => enter(e.target.value)}
                        placeholder="Find the annual report on the filings register"
                      />
                    </label>
                    {workbook ? (
                      <small>
                        Choose the visible cells next. Pilot will ask before
                        reading Excel.
                      </small>
                    ) : (
                      <>
                        <label>
                          Public page or PDF
                          <input
                            type="url"
                            required
                            readOnly={busy}
                            value={url}
                            onChange={e => address(e.target.value)}
                            placeholder="https://"
                          />
                        </label>
                        <label className="pilot-plan-mode">
                          Plan type
                          <select
                            value={
                              mode === 'suggest' && !suggest ? 'auto' : mode
                            }
                            disabled={busy || listening}
                            onChange={event => {
                              setMode(event.target.value);
                              fail('');
                            }}
                          >
                            <option value="auto">Use request keywords</option>
                            <option value="filing">Find a filing</option>
                            <option value="table">Read a table</option>
                            {config.canPlan && (
                              <option value="suggest">
                                Ask the on-device model
                              </option>
                            )}
                          </select>
                        </label>
                        {suggest && (
                          <small>
                            Only the request text goes to the model. It can
                            suggest a filing or a table. Direct PDF links skip
                            this step.
                          </small>
                        )}
                      </>
                    )}
                    <Button
                      type="submit"
                      variant="primary"
                      disabled={busy || listening}
                    >
                      {workbook
                        ? 'Choose Excel range'
                        : busy
                          ? 'Planning…'
                          : 'Show plan'}
                    </Button>
                  </form>
                  {!!config.comparisons?.length && (
                    <details className="pilot-recent">
                      <summary>Recent filing comparisons</summary>
                      {config.comparisons.map(item => (
                        <button
                          type="button"
                          key={item.id}
                          disabled={busy || listening}
                          onClick={() =>
                            void run('pilot_reopen_comparison', { id: item.id })
                          }
                        >
                          <bdi>{item.title}</bdi>
                          <small>
                            {new Date(item.at * 1000).toLocaleDateString()}
                          </small>
                        </button>
                      ))}
                    </details>
                  )}
                </>
              )}
            </>
          )}
          {job && (
            <>
              <article className="pilot-quote">
                <small>
                  <Mic /> {sheet ? 'Your request' : 'You said'}{' '}
                  <code>On this device</code>
                </small>
                {job.goal}
              </article>
              <ol>
                {job.plan.map((step, i) => (
                  <li key={i} data-current={i === stage} data-done={i < stage}>
                    {i < stage ? <CircleCheck /> : <CircleDashed />}
                    <div>
                      {i === stage && file && chosen ? (
                        <>
                          Download “<bdi>{filingTitle(chosen)}</bdi>”
                        </>
                      ) : (
                        step
                      )}
                      {i === 0 && i < stage && links && (
                        <small>Read the public page without scripts</small>
                      )}
                      {i === 1 && i < stage && !!links?.length && (
                        <small>{linkSummary(links)} found</small>
                      )}
                      {i === stage && choosingEarlier && (
                        <small>
                          {busy
                            ? 'Comparing saved text'
                            : 'Choose the earlier filing'}
                        </small>
                      )}
                      {i === stage && !terminal(job) && (
                        <small>
                          {busy
                            ? 'Working'
                            : file
                              ? 'Needs your yes'
                              : job.phase === 'choose'
                                ? job.result?.search
                                  ? links?.length
                                    ? 'Search or choose a link'
                                    : 'Search the register'
                                  : 'Choose a link'
                                : job.phase === 'paused'
                                  ? 'Paused'
                                  : searching
                                    ? 'Approve this search'
                                    : sheet
                                      ? 'Needs your yes'
                                      : 'No browser cookies or scripts'}
                        </small>
                      )}
                    </div>
                  </li>
                ))}
              </ol>
              {(!!job.events.length || canGoBack) && (
                <div className="pilot-activity">
                  {canGoBack && (
                    <Button
                      variant="ghost"
                      className="pilot-back"
                      disabled={busy}
                      onClick={e => {
                        if (
                          e.isTrusted &&
                          document.hasFocus() &&
                          panel.current?.contains(e.currentTarget)
                        )
                          void run('pilot_back', { id: job.id });
                      }}
                    >
                      <ArrowLeft />
                      {reviewing ? 'Back to register' : 'Previous page'}
                    </Button>
                  )}
                  {!!job.events.length && (
                    <details
                      className="pilot-event"
                      open={
                        (terminal(job) && !choosingEarlier) ||
                        job.phase === 'paused'
                      }
                    >
                      <summary>Step history</summary>
                      {job.events.map((event, i) => (
                        <p key={i}>{event.result}</p>
                      ))}
                    </details>
                  )}
                </div>
              )}
              {!!job.failures && job.lastFailure && (
                <p role="alert" className="pilot-failure">
                  {job.lastFailure}{' '}
                  {job.phase !== 'blocked' &&
                    !terminal(job) &&
                    'One retry left.'}
                </p>
              )}
              {job.result?.tableEvidence?.excel?.preview &&
                job.result.source && (
                  <SheetPreview
                    image={job.result.tableEvidence.excel.preview}
                    label={job.result.source}
                  />
                )}
              {job.result?.browserPreview && (
                <SavedPreview image={job.result.browserPreview} />
              )}
              {job.phase === 'choose' && job.result?.search && (
                <form
                  className="pilot-search"
                  onSubmit={event => {
                    event.preventDefault();
                    if (
                      !event.isTrusted ||
                      !document.hasFocus() ||
                      !panel.current?.contains(event.currentTarget) ||
                      !job.result?.sourceHash ||
                      !canSearch
                    )
                      return;
                    void run('pilot_search', {
                      id: job.id,
                      term: query.trim(),
                      sourceHash: job.result.sourceHash,
                    });
                  }}
                >
                  <label>
                    Search this register
                    <input
                      type="search"
                      name="public-term"
                      value={query}
                      minLength={2}
                      maxLength={100}
                      disabled={busy || !canSearch}
                      autoComplete="off"
                      spellCheck={false}
                      required
                      onChange={e => typeQuery(e.target.value)}
                      placeholder="Company name or filing title"
                    />
                  </label>
                  <small>
                    <bdi dir="ltr">{job.result.search.action}</bdi>
                  </small>
                  {canSearch ? (
                    <>
                      <small>
                        Use public information only. The term will appear in the
                        saved address. Review the search before sending it.
                      </small>
                      <Button
                        type="submit"
                        disabled={busy || query.trim().length < 2}
                      >
                        Review search
                      </Button>
                    </>
                  ) : (
                    <small>
                      To search, enable page views for Playwright in Pilot
                      settings.
                    </small>
                  )}
                </form>
              )}
              {job.phase === 'choose' && !!links?.length && (
                <FilingChoices
                  links={links}
                  hint={job.result?.suggestion}
                  limited={job.result?.limited}
                  filter={linkFilter}
                  change={filterLinks}
                  busy={busy}
                  choose={chooseLink}
                />
              )}
              {!busy && sheet && job.phase === 'read' && (
                <SheetApproval selection={sheet} approve={approve} />
              )}
              {!busy && !sheet && (file || job.phase === 'read') && source && (
                <article className="pilot-approval" aria-live="polite">
                  <h2>
                    <Hand />
                    {file
                      ? 'Download this file?'
                      : searching
                        ? 'Send this public search?'
                        : job.allowed
                          ? 'Read this approved site?'
                          : 'Allow Pilot to read this site?'}
                  </h2>
                  <dl>
                    {file && (
                      <>
                        <dt>File</dt>
                        <dd>
                          <bdi>
                            {chosen
                              ? filingTitle(chosen)
                              : source.split('/').at(-1)}
                          </bdi>
                          {' · PDF · '}
                          {chosen?.size
                            ? chosen.size + ' listed'
                            : 'up to 50 MB'}
                        </dd>
                        {chosen?.issuer && (
                          <>
                            <dt>Issuer</dt>
                            <dd>
                              <bdi>{chosen.issuer}</bdi>
                            </dd>
                          </>
                        )}
                        {chosen?.filed && (
                          <>
                            <dt>Filed</dt>
                            <dd>
                              <code>{chosen.filed}</code>
                            </dd>
                          </>
                        )}
                      </>
                    )}
                    {following && chosen && (
                      <>
                        <dt>Page</dt>
                        <dd>
                          <bdi>{filingTitle(chosen)}</bdi>
                        </dd>
                      </>
                    )}
                    {searching && (
                      <>
                        <dt>Search</dt>
                        <dd>
                          <bdi>{job.result?.pendingTerm}</bdi>
                        </dd>
                      </>
                    )}
                    <dt>{searching ? 'Send to' : 'From'}</dt>
                    <dd>
                      <bdi dir="ltr">{source}</bdi>
                      {crossSite && (
                        <strong className="different-host">
                          Different host from the register
                        </strong>
                      )}
                    </dd>
                    <dt>Goes to</dt>
                    <dd>
                      {file || job.plan[1] === 'Read its tables'
                        ? 'Your workspace, then the Library'
                        : preview
                          ? 'Panel and saved preview'
                          : 'This panel only'}
                    </dd>
                  </dl>
                  {!file && !!config?.previews?.length && (
                    <div className="pilot-preview-option">
                      <label>
                        {searching
                          ? 'Choose a browser for this search'
                          : 'Browser preview'}
                        <select
                          value={previewId}
                          onChange={e => {
                            if (e.nativeEvent.isTrusted)
                              selectPreview(e.target.value);
                          }}
                        >
                          <option value="">
                            {searching ? 'Select Playwright' : 'No browser'}
                          </option>
                          {previewChoices.map(p => (
                            <option key={previewKey(p)} value={previewKey(p)}>
                              {p.page ? 'Page view' : 'Text extract'} ·{' '}
                              {p.commandHash.slice(0, 12)}
                            </option>
                          ))}
                        </select>
                      </label>
                      {preview && (
                        <p>
                          {preview.page
                            ? (searching
                                ? 'Type this public term in isolated Playwright and send it to the register once. The address includes the search term. '
                                : following
                                  ? 'Follow this link in isolated Playwright. '
                                  : 'Open this address in isolated Playwright. ') +
                              'The server receives a static page without form fields or scripts. Save a screenshot in the workspace.'
                            : 'Start Playwright once with the public address and extracted text. Save a screenshot of the first rows or links in the workspace.'}
                        </p>
                      )}
                    </div>
                  )}
                  <footer>
                    <Button
                      variant="primary"
                      disabled={busy || (searching && !preview?.page)}
                      onClick={e => approve(e, 'once')}
                    >
                      <Check />
                      {searching
                        ? 'Type and search once'
                        : !file && preview
                          ? 'Read and preview once'
                          : !file && job.allowed
                            ? 'Read page'
                            : 'Allow once'}
                    </Button>
                    {!file && !searching && !job.allowed && !preview && (
                      <Button
                        disabled={busy}
                        onClick={e => approve(e, 'always')}
                      >
                        Always on this site
                      </Button>
                    )}
                    <Button
                      variant="ghost"
                      disabled={busy}
                      onClick={e => approve(e, 'deny')}
                    >
                      No
                    </Button>
                  </footer>
                </article>
              )}
              {job.phase === 'done' && job.result?.documentId && (
                <article className="pilot-saved">
                  <strong>
                    {job.result.rows ? 'Table extract saved' : 'Filing saved'}
                  </strong>
                  <small>{job.result.source}</small>
                  {job.result.rows && (
                    <small>
                      {job.result.rows.length}{' '}
                      {job.result.rows.length === 1 ? 'row' : 'rows'}
                      {job.result.tableEvidence?.partial
                        ? ' · Partial extract'
                        : ''}
                    </small>
                  )}
                  <Button
                    disabled={busy}
                    onClick={() => {
                      const document = job.result?.documentId;
                      if (document) {
                        if (!dock) close();
                        openDocument(document);
                      }
                    }}
                  >
                    Open in Library
                  </Button>
                </article>
              )}
              {job.phase === 'done' &&
                job.comparisonRequested &&
                job.result?.documentId && (
                  <EarlierFiling
                    key={job.id}
                    id={job.id}
                    busy={busy}
                    done={comparison}
                    compare={args => void compareFilings(args)}
                    open={(document, page) => {
                      if (!dock) close();
                      openDocument(document, page);
                    }}
                  />
                )}
              {job.phase === 'blocked' && (
                <p>Pilot stopped. Review the source before trying again.</p>
              )}
              {job.phase === 'paused' && (
                <section>
                  <p>You have control. Resume to review the next step.</p>
                  <Button
                    disabled={busy}
                    onClick={event => {
                      if (event.isTrusted && document.hasFocus()) {
                        void run('pilot_resume', { id: job.id });
                      }
                    }}
                  >
                    Resume
                  </Button>
                </section>
              )}
              {terminal(job) && (
                <Button
                  disabled={busy}
                  onClick={() => {
                    update(undefined);
                    setComparison(undefined);
                    enter('');
                    address('');
                    void options()
                      .then(set)
                      .catch(e => fail(String(e)));
                  }}
                >
                  New request
                </Button>
              )}
            </>
          )}
          <Permissions excel={config?.excel} />
        </div>
        <footer>
          <button
            type="button"
            aria-label="Hold to speak"
            disabled={!voice || !!job || busy || excel}
            onPointerDown={e => {
              if (e.isTrusted && e.button === 0 && e.isPrimary) {
                e.currentTarget.setPointerCapture(e.pointerId);
                start();
              }
            }}
            onPointerCancel={() => mic.current?.abort('cancel')}
            onLostPointerCapture={() => mic.current?.abort('release')}
          >
            <Mic />
          </button>
          <div>
            {watching
              ? 'Pilot is watching'
              : job
                ? state
                : voice && !excel
                  ? 'Hold Ctrl J and speak, or type'
                  : 'Type your request'}
            <small>
              {watching
                ? 'Moving the mouse hands control back to you'
                : job
                  ? 'Pilot is no longer watching'
                  : 'Review the plan before Pilot starts'}
            </small>
          </div>
          {spoken && (
            <IconButton
              className="pilot-mute"
              label={
                muted
                  ? 'Unmute Pilot for this session'
                  : 'Mute Pilot for this session'
              }
              onClick={() => mute(value => !value)}
            >
              {muted ? <VolumeX /> : <Volume2 />}
            </IconButton>
          )}
        </footer>
      </aside>
    </>
  );
}
