import type { InferenceConfiguration, InferenceStatus } from '@contracts/index';
import { Cpu, RefreshCw, ShieldCheck } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';
import { configureLocalInference, getInferenceConfiguration } from '@/lib/ipc';
import {
  discover,
  readNetwork,
  type LocalServer,
  type Network,
} from '@/modules/settings/data';
import { Button, Dialog, SegmentedControl, Tag } from '@/ui';

interface LlmConfigurationDialogProps {
  status: InferenceStatus;
  sample?: boolean;
  onClose: () => void;
  onStatus: (status: InferenceStatus) => void;
}

const presets = [
  { value: 'LM Studio', label: 'LM Studio', base: 'http://127.0.0.1:1234/v1' },
  { value: 'Ollama', label: 'Ollama', base: 'http://127.0.0.1:11434/v1' },
  { value: 'Custom', label: 'Another address', base: '' },
];
const errorText = (value: unknown) =>
  value instanceof Error ? value.message : String(value);

export function LlmConfigurationDialog({
  status,
  sample = false,
  onClose,
  onStatus,
}: LlmConfigurationDialogProps) {
  const [configuration, setConfiguration] = useState<InferenceConfiguration>();
  const [network, setNetwork] = useState<Network>();
  const [provider, setProvider] = useState('LM Studio');
  const [label, setLabel] = useState('LM Studio');
  const [baseUrl, setUrl] = useState(presets[0].base);
  const [model, setModel] = useState('');
  const [servers, setServers] = useState<LocalServer[]>();
  const [busy, setBusy] = useState<'save' | 'find'>();
  const [error, setError] = useState('');
  useEffect(() => {
    let active = true;
    void Promise.all([getInferenceConfiguration(), readNetwork()])
      .then(([saved, data]) => {
        if (!active) return;
        setNetwork(data);
        setConfiguration(saved);
        if (saved.baseUrl) {
          const base = saved.baseUrl.replace(/\/$/, '');
          const preset = presets.find(item => item.base === base);
          setProvider(preset?.value ?? 'Custom');
          setLabel(saved.providerLabel || preset?.label || 'Custom');
          setUrl(base);
          setModel(saved.model ?? '');
        }
      })
      .catch(e => {
        if (active) setError(errorText(e));
      });
    return () => {
      active = false;
    };
  }, []);

  const blocked = sample || !network?.started || network.offline;
  const disabled = !!busy || blocked || !configuration || configuration.managed;
  const server = servers?.find(item => item.provider === provider);
  function select(name: string) {
    const preset = presets.find(p => p.value === name);
    if (!preset || busy) return;
    setProvider(name);
    setLabel(name);
    setUrl(preset.base);
    setModel(servers?.find(s => s.provider === name)?.models[0]?.id ?? '');
    setError('');
  }
  async function find() {
    if (disabled) return;
    setBusy('find');
    setError('');
    try {
      const available = await discover();
      setServers(available);
      const current = available.find(s => s.provider === provider);
      if (current?.models.length && !current.models.some(m => m.id === model))
        setModel(current.models[0].id);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(undefined);
    }
  }
  async function save(event: FormEvent) {
    event.preventDefault();
    if (disabled) return;
    setBusy('save');
    setError('');
    try {
      const next = await configureLocalInference({
        providerLabel: label.trim(),
        baseUrl: baseUrl.trim(),
        model: model.trim(),
      });
      if (next.state !== 'ready') {
        setError(next.message);
        return;
      }
      onStatus(next);
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(undefined);
    }
  }
  return (
    <Dialog title="Model configuration" onClose={onClose} busy={!!busy}>
      <form className="model-chooser" onSubmit={event => void save(event)}>
        <div className="model-selected">
          <Cpu />
          <div>
            <strong>{status.providerLabel || 'No model configured'}</strong>
            <code>
              {status.model ?? 'Local checks and reports are available.'}
            </code>
          </div>
          <Tag>{blocked && network ? 'Offline' : status.state}</Tag>
        </div>
        {sample ? (
          <p>Model connections are off in the sample workspace.</p>
        ) : configuration?.managed ? (
          <p>
            <ShieldCheck /> Your environment manages this model. Its settings
            are read-only.
          </p>
        ) : network && blocked ? (
          <p>
            To connect a model, turn off offline mode in Settings → Network.
          </p>
        ) : (
          configuration &&
          network && (
            <>
              <SegmentedControl
                label="Model provider"
                options={presets}
                value={provider}
                onChange={select}
              />
              {provider === 'Custom' ? (
                <>
                  <label>
                    Provider name
                    <input
                      value={label}
                      required
                      maxLength={80}
                      disabled={!!busy}
                      onChange={e => setLabel(e.target.value)}
                    />
                  </label>
                  <label>
                    Base URL
                    <input
                      type="url"
                      value={baseUrl}
                      required
                      maxLength={500}
                      disabled={!!busy}
                      placeholder="http://localhost:8000/v1"
                      onChange={e => setUrl(e.target.value)}
                    />
                  </label>
                  <small>
                    Use a local or private network address. Public hosts require
                    confirmation in Settings → Network.
                  </small>
                </>
              ) : (
                <>
                  <div className="model-discover">
                    <code>{baseUrl}</code>
                    <Button disabled={disabled} onClick={() => void find()}>
                      <RefreshCw />
                      {busy === 'find' ? 'Looking…' : 'Find models'}
                    </Button>
                  </div>
                  <small>
                    {server
                      ? server.models.length
                        ? 'Choose an installed model or enter its exact ID.'
                        : server.found
                          ? 'The server has no installed models.'
                          : 'Server unavailable. Start the local server and try again.'
                      : 'Find models checks LM Studio and Ollama on this computer.'}
                  </small>
                </>
              )}
              <label>
                Exact model ID
                <input
                  value={model}
                  required
                  maxLength={240}
                  disabled={!!busy}
                  list="installed-models"
                  placeholder="Enter a model ID"
                  onChange={e => setModel(e.target.value)}
                />
                <datalist id="installed-models">
                  {server?.models.map(m => (
                    <option value={m.id} key={m.id} />
                  ))}
                </datalist>
              </label>
              <small>
                The connection check uses sample text. A successful check saves
                this configuration.
              </small>
            </>
          )
        )}
        {error && <p role="alert">{error}</p>}
        <footer>
          <Button disabled={!!busy} onClick={onClose}>
            {blocked || configuration?.managed ? 'Close' : 'Cancel'}
          </Button>
          {!blocked && !configuration?.managed && (
            <Button
              variant="primary"
              type="submit"
              disabled={
                disabled || !label.trim() || !model.trim() || !baseUrl.trim()
              }
            >
              {busy === 'save' ? 'Checking…' : 'Check and save'}
            </Button>
          )}
        </footer>
      </form>
    </Dialog>
  );
}
