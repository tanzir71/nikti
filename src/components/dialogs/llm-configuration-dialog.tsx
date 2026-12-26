import type { InferenceConfiguration, InferenceStatus } from '@contracts/index';
import { Check, CircleDashed, Settings2, ShieldCheck, X } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { configureLocalInference, getInferenceConfiguration } from '@/lib/ipc';

interface LlmConfigurationDialogProps {
  status: InferenceStatus;
  onClose: () => void;
  onStatus: (status: InferenceStatus) => void;
}

export function LlmConfigurationDialog({ status, onClose, onStatus }: LlmConfigurationDialogProps) {
  const [configuration, setConfiguration] = useState<InferenceConfiguration | null>(null);
  const [providerLabel, setProviderLabel] = useState('LM Studio');
  const [baseUrl, setBaseUrl] = useState('http://127.0.0.1:1234/v1');
  const [model, setModel] = useState('qwen/qwen3.5-9b');
  const [busy, setBusy] = useState(false);
  const [configurationError, setConfigurationError] = useState<string | null>(null);

  useEffect(() => {
    getInferenceConfiguration().then((next) => {
      setConfiguration(next);
      if (next.providerLabel) setProviderLabel(next.providerLabel);
      if (next.baseUrl) setBaseUrl(next.baseUrl);
      if (next.model) setModel(next.model);
    }).catch((error: unknown) => setConfigurationError(errorText(error)));
  }, []);

  async function save(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setConfigurationError(null);
    try {
      const next = await configureLocalInference({ providerLabel, baseUrl, model });
      onStatus(next);
      onClose();
    } catch (error) {
      setConfigurationError(errorText(error));
    } finally {
      setBusy(false);
    }
  }

  const managed = configuration?.managed ?? false;
  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={(event) => {
      if (!busy && event.target === event.currentTarget) onClose();
    }}>
      <section className="dialog llm-dialog" role="dialog" aria-modal="true" aria-labelledby="llm-dialog-title">
        <button className="dialog-close" type="button" onClick={onClose} aria-label="Close model configuration" disabled={busy}><X /></button>
        <span className="dialog-mark"><Settings2 /></span>
        <h2 id="llm-dialog-title">Model configuration</h2>
        <p>Connect an optional OpenAI-compatible model running on this computer or private network. Core analysis remains available without it.</p>
        <div className={`llm-current-status ${status.state}`}><span>{status.state === 'ready' ? <Check /> : <CircleDashed />}</span><div><strong>{status.providerLabel ?? 'Optional local model'}</strong><small>{status.model ?? 'No model configured'}</small></div></div>
        {managed ? (
          <div className="llm-managed-note"><ShieldCheck /><p><strong>Managed by deployment.</strong> This configuration is read-only in the desktop app.</p></div>
        ) : (
          <form onSubmit={(event) => void save(event)}>
            <div className="llm-presets">
              <button type="button" onClick={() => { setProviderLabel('LM Studio'); setBaseUrl('http://127.0.0.1:1234/v1'); }}>LM Studio</button>
              <button type="button" onClick={() => { setProviderLabel('Ollama'); setBaseUrl('http://127.0.0.1:11434/v1'); }}>Ollama</button>
            </div>
            <label>Provider name<input value={providerLabel} maxLength={80} onChange={(event) => setProviderLabel(event.target.value)} required /></label>
            <label>Base URL<input value={baseUrl} maxLength={500} onChange={(event) => setBaseUrl(event.target.value)} placeholder="http://127.0.0.1:1234/v1" required /></label>
            <label>Exact model ID<input value={model} maxLength={200} onChange={(event) => setModel(event.target.value)} placeholder="qwen/qwen3.5-9b" required /></label>
            <button className="dialog-primary" type="submit" disabled={busy || !providerLabel.trim() || !baseUrl.trim() || !model.trim()}>{busy ? 'Saving and checking…' : 'Save configuration'}</button>
          </form>
        )}
        {configurationError && <p className="dialog-error" role="alert">{configurationError}</p>}
        <small>Local endpoints only · cloud inference remains deployment-managed</small>
      </section>
    </div>
  );
}

function errorText(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}
