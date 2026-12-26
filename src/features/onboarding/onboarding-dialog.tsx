import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { ArrowRight, Check, Folder, GlobeLock } from 'lucide-react';
import { PRODUCT_NAME } from '@/brand';
import { modelDetail, type ModelCheck } from './model-status';
import { BrandWordmark, Button, Toggle } from '@/ui';
import { getInferenceConfiguration } from '@/lib/ipc';
import type { InferenceStatus } from '@contracts/index';
import {
  asChoices,
  chooseFolder,
  initialChoices,
  packs,
  readNetwork,
  saveNetwork,
  setPack,
  switchFolder,
  workspaceInfo,
  type LocalServer,
} from '@/modules/settings/data';

type Props = {
  cachedStatus?: ModelCheck;
  onDone: (sample: boolean) => Promise<void>;
  onClose?: () => void;
};
const options = ['LM Studio', 'Ollama', 'Another address', 'No model'];

export function OnboardingDialog({ onDone, onClose, cachedStatus }: Props) {
  const modal = useRef<HTMLDialogElement>(null);
  const [path, setPath] = useState('');
  const [chosen, pick] = useState('');
  const [provider, select] = useState('LM Studio');
  const [choices, set] = useState(initialChoices);
  const [address, enter] = useState('');
  const [model, choose] = useState('');
  const [managed, lock] = useState(false);
  const [servers, list] = useState<LocalServer[]>([]);
  const [contact, ask] = useState(false);
  const [busy, wait] = useState(false);
  const [error, fail] = useState('');
  const [ready, loaded] = useState(false);
  const [warning, warn] = useState<number>();
  const [probe, setProbe] = useState<ModelCheck | undefined>(cachedStatus);
  const [needsChoice, setNeedsChoice] = useState(false);
  const [configured, setConfigured] = useState(false);
  const [attempt, retry] = useState(0);

  useLayoutEffect(() => {
    const element = modal.current;
    if (element?.showModal) element.showModal();
    else element?.setAttribute('open', '');
    return () => element?.close?.();
  }, []);

  useEffect(() => {
    let live = true;
    void Promise.all([
      workspaceInfo(),
      readNetwork(),
      getInferenceConfiguration(),
    ])
      .then(([workspace, data, inference]) => {
        if (!live) return;
        setPath(workspace.path);
        lock(inference.managed);
        if (data.started) {
          setConfigured(true);
          set(asChoices(data));
        }
        if (data.started || inference.managed) {
          select(
            !inference.model
              ? 'No model'
              : options.includes(inference.providerLabel ?? '')
                ? inference.providerLabel!
                : 'Another address',
          );
          enter(inference.baseUrl ?? '');
          choose(inference.model ?? '');
        }
        loaded(true);
      })
      .catch(e => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
    };
  }, [attempt]);
  const noModel = provider === 'No model';
  async function start(sample: boolean) {
    if (busy) return;
    if (sample) {
      wait(true);
      try {
        await onDone(true);
      } catch (e) {
        fail(String(e));
      } finally {
        wait(false);
      }
      return;
    }
    if (
      choices.sources.includes('sec_edgar') &&
      !choices.offline &&
      !choices.contact.trim()
    ) {
      ask(true);
      return;
    }
    if (
      !choices.offline &&
      provider === 'Another address' &&
      (!address.trim() || !model.trim())
    ) {
      fail('Enter a model address and model ID, or choose No model.');
      return;
    }
    wait(true);
    fail('');
    try {
      const config =
        choices.offline && !choices.contact.trim()
          ? setPack(choices, 0, false)
          : !choices.sources.includes('sec_edgar') && !configured
            ? { ...choices, contact: '' }
            : choices;
      if (!managed && !noModel && !choices.offline) {
        const {
          servers: found,
          status,
          chooseModel,
        } = await invoke<{
          servers: LocalServer[];
          status: InferenceStatus | null;
          chooseModel?: boolean;
        }>('setup_model', {
          choices: config,
          input: { baseUrl: address, model, providerLabel: provider },
          acceptedContextLength: warning ?? null,
        });
        list(found);
        setProbe(status ?? undefined);
        if (chooseModel) {
          choose('');
          warn(undefined);
          setNeedsChoice(true);
          fail(
            'Choose an installed model for ' +
              provider +
              ' or select No model.',
          );
          return;
        }
        if (!status) {
          fail(
            'No model found at ' +
              provider +
              '. Choose another server or No model.',
          );
          warn(undefined);
          return;
        }
        if (status.model) choose(status.model);
        if (status.state !== 'ready') {
          fail(status.message);
          warn(undefined);
          return;
        }
        if (
          warning !== status.contextLength &&
          status.contextLength != null &&
          status.contextLength < 8192
        ) {
          warn(status.contextLength);
          return;
        }
      }
      if (!managed && (noModel || choices.offline))
        await invoke('disable_model');
      await saveNetwork(config);
      if (chosen && chosen !== path) {
        await switchFolder(chosen);
        return;
      }
      await onDone(false);
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <dialog
      className="first-run"
      aria-labelledby="setup-title"
      ref={modal}
      onCancel={event => {
        event.preventDefault();
        if (!busy) onClose?.();
      }}
    >
      <div className="setup">
        <BrandWordmark />
        <header>
          <h1 id="setup-title">Three choices, then you are in. No account.</h1>
          <p>
            {PRODUCT_NAME} runs on this computer. It needs a folder, a model and
            the public sources you want. All three can be changed later in
            Settings.
          </p>
        </header>
        <div className="setup-cards">
          <section>
            <h2>
              <span>1</span>Workspace folder
            </h2>
            <div className="setup-path">
              <Folder />
              <code title={chosen || path}>
                {chosen || path || 'Opening workspace…'}
              </code>
              <Button
                disabled={busy}
                onClick={() =>
                  void chooseFolder()
                    .then(folder => {
                      if (folder) pick(folder);
                    })
                    .catch(e => fail(String(e)))
                }
              >
                Choose
              </Button>
            </div>
            <p>Your workspace holds these files.</p>
            {[
              'The database and search index',
              'Documents you import',
              'Call recordings and transcripts',
              'Reports and their receipts',
            ].map(label => (
              <div key={label} className="setup-item">
                <Check />
                {label}
              </div>
            ))}
            <small>
              {chosen
                ? 'Start restarts the app and copies your workspace. The previous folder is kept.'
                : 'Back it up like any other folder.'}
            </small>
          </section>
          <section>
            <h2>
              <span>2</span>Model
            </h2>
            {options.map((name, i) => {
              const result = servers.find(s => s.provider === name);
              const checked = choices.offline ? i === 3 : provider === name;
              const detail =
                i < 2
                  ? modelDetail(name, checked ? model : '', result, probe)
                  : i === 2
                    ? 'Any OpenAI-compatible server on this machine or your network.'
                    : 'Checks, search, tables and reports work without one.';
              const showSelect =
                checked &&
                result &&
                result.models.length > 0 &&
                (needsChoice || result.models.length > 1);
              return (
                <div
                  key={name}
                  data-checked={checked}
                  data-unavailable={Boolean(
                    (result && !result.models.length) ||
                      (checked &&
                        probe?.providerLabel === name &&
                        model === probe.model &&
                        (probe.state === 'incompatible' ||
                          probe.state === 'unreachable' ||
                          warning != null)),
                  )}
                  className="setup-option"
                >
                  <label>
                    <input
                      type="radio"
                      name="provider"
                      checked={checked}
                      disabled={!ready || busy || managed || choices.offline}
                      onChange={() => {
                        select(name);
                        choose(
                          result?.models.length === 1
                            ? result.models[0].id
                            : '',
                        );
                        setNeedsChoice((result?.models.length ?? 0) > 1);
                        warn(undefined);
                        fail('');
                      }}
                    />
                    <span>
                      {name}
                      {checked && i < 2 && model ? ' · ' + model : ''}
                      <small>{detail}</small>
                    </span>
                  </label>
                  {checked && i === 2 && (
                    <>
                      <input
                        placeholder="http://localhost:8000/v1"
                        disabled={busy || managed}
                        value={address}
                        aria-label="Server address"
                        onChange={e => {
                          enter(e.target.value);
                          warn(undefined);
                        }}
                      />
                      <input
                        aria-label="Model ID"
                        placeholder="Model ID"
                        disabled={busy || managed}
                        value={model}
                        onChange={e => {
                          choose(e.target.value);
                          warn(undefined);
                        }}
                      />
                    </>
                  )}
                  {showSelect && result && (
                    <select
                      aria-label="Installed model"
                      autoFocus={needsChoice}
                      disabled={busy || managed}
                      value={model}
                      onChange={e => {
                        choose(e.target.value);
                        setNeedsChoice(false);
                        fail('');
                        warn(undefined);
                      }}
                    >
                      <option value="" disabled>
                        Choose a model
                      </option>
                      {result.models.map(m => (
                        <option key={m.id} value={m.id}>
                          {m.id}
                          {m.context != null
                            ? ' · ' + m.context.toLocaleString() + ' tokens'
                            : ''}
                        </option>
                      ))}
                    </select>
                  )}
                </div>
              );
            })}
            {managed && <small>Model configured by the environment.</small>}
          </section>
          <section>
            <h2>
              <span>3</span>Public sources
            </h2>
            {packs.map((pack, i) => (
              <div key={pack.name} className="setup-source">
                <div>
                  {pack.name}
                  <small>{pack.detail}</small>
                </div>
                <Toggle
                  hideLabel
                  label={pack.name}
                  disabled={!ready || busy || choices.offline}
                  checked={
                    !choices.offline &&
                    pack.ids.some(id => choices.sources.includes(id))
                  }
                  onChange={enabled => {
                    set(setPack(choices, i, enabled));
                    if (!i) ask(enabled);
                  }}
                />
              </div>
            ))}
            <div className="setup-offline">
              <GlobeLock />
              Stay fully offline
              <Toggle
                hideLabel
                label="Stay fully offline"
                checked={choices.offline}
                disabled={!ready || busy}
                onChange={offline => {
                  set({ ...choices, offline });
                  warn(undefined);
                  fail('');
                }}
              />
            </div>
            {contact &&
              !choices.offline &&
              choices.sources.includes('sec_edgar') && (
                <label className="setup-contact">
                  SEC contact email
                  <input
                    autoFocus
                    type="email"
                    disabled={busy || !choices.sources.includes('sec_edgar')}
                    value={choices.contact}
                    onChange={e => set({ ...choices, contact: e.target.value })}
                  />
                  <small>
                    The SEC requires a contact in its request header. It stays
                    here and goes only to sec.gov.
                  </small>
                </label>
              )}
          </section>
        </div>
        {(warning != null || error) && (
          <p role="alert">
            {error ||
              'The model context is ' +
                warning?.toLocaleString() +
                ' tokens. Set it to at least 8,192 for longer documents, or continue with this limit.'}
          </p>
        )}
        {!ready && error && (
          <Button
            disabled={busy}
            onClick={() => {
              fail('');
              retry(previous => previous + 1);
            }}
          >
            Retry loading settings
          </Button>
        )}
        <footer>
          <span className="type-mono-meta">
            No telemetry · No background update checks
          </span>
          {onClose && (
            <Button variant="ghost" disabled={busy} onClick={onClose}>
              Cancel
            </Button>
          )}
          <Button
            variant="ghost"
            onClick={() => void start(true)}
            disabled={busy}
          >
            Open the sample workspace
          </Button>
          <Button
            variant="primary"
            onClick={() => void start(false)}
            disabled={
              !ready || busy || (needsChoice && !model && !choices.offline)
            }
          >
            <ArrowRight aria-hidden="true" />
            {busy
              ? 'Starting…'
              : warning != null
                ? 'Continue'
                : chosen
                  ? 'Start and restart'
                  : 'Start'}
          </Button>
        </footer>
      </div>
    </dialog>
  );
}
