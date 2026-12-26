import { PRODUCT_NAME } from '@/brand';
import {
  ArrowRight,
  BrainCircuit,
  Check,
  CircleDashed,
  Database,
  MessageSquareText,
  RefreshCcw,
  X,
} from 'lucide-react';
import { useEffect } from 'react';

import type { InferenceStatus, Readiness } from '@contracts/index';

interface OnboardingDialogProps {
  readiness: Readiness | null;
  inference: InferenceStatus;
  checking: boolean;
  quickChecksEnabled: boolean;
  onQuickChecksChange: (enabled: boolean) => void;
  onConfigureModel: () => void;
  onOpenSources: () => void;
  onRecheck: () => void;
  onDone: () => void;
  onSkip: () => void;
}

export function OnboardingDialog({
  readiness,
  inference,
  checking,
  quickChecksEnabled,
  onQuickChecksChange,
  onConfigureModel,
  onOpenSources,
  onRecheck,
  onDone,
  onSkip,
}: OnboardingDialogProps) {
  useEffect(() => {
    const close = (event: globalThis.KeyboardEvent) => {
      if (event.key === 'Escape') onSkip();
    };
    window.addEventListener('keydown', close);
    return () => window.removeEventListener('keydown', close);
  }, [onSkip]);

  const modelReady = inference.state === 'ready';
  const hasEvidence = (readiness?.entityCount ?? 0) > 0 || (readiness?.indexedDocumentCount ?? 0) > 0;
  const modelDetail = inferenceDetail(inference);
  const modelAction = inference.state === 'unreachable' ? onRecheck : onConfigureModel;
  const modelActionLabel = inference.state === 'unreachable' ? 'Check again' : 'Set up';

  return (
    <div className="onboarding-backdrop" role="presentation" onMouseDown={(event) => {
      if (event.target === event.currentTarget) onSkip();
    }}>
      <section className="onboarding-dialog" role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
        <button className="onboarding-close" type="button" onClick={onSkip} aria-label="Skip onboarding"><X /></button>
        <span className="onboarding-eyebrow">QUICK START</span>
        <h1 id="onboarding-title">Ready in under a minute</h1>
        <p className="onboarding-intro">{PRODUCT_NAME} keeps calculations local, cites evidence, and shows what it could not verify.</p>

        <ol className="onboarding-steps">
          <li data-ready={modelReady}>
            <span className="onboarding-step-icon"><BrainCircuit /></span>
            <div>
              <strong>Local model <small>{modelReady ? 'Ready' : 'Optional'}</small></strong>
              <p>{modelDetail}</p>
            </div>
            {!modelReady && inference.state !== 'checking' && (
              <button type="button" className="quiet-button" onClick={modelAction} disabled={checking}>
                {inference.state === 'unreachable' ? <RefreshCcw /> : <CircleDashed />}
                {checking ? 'Checking…' : modelActionLabel}
              </button>
            )}
            {modelReady && <Check className="onboarding-step-check" aria-label="Ready" />}
          </li>
          <li data-ready={hasEvidence}>
            <span className="onboarding-step-icon"><Database /></span>
            <div>
              <strong>Add evidence <small>{hasEvidence ? 'Ready' : 'Next'}</small></strong>
              <p>{hasEvidence
                ? `${readiness?.entityCount ?? 0} entities · ${readiness?.indexedDocumentCount ?? 0} indexed documents`
                : 'Attach a PDF or XLSX to a new thread, or browse public sources.'}</p>
            </div>
            {!hasEvidence && <button type="button" className="quiet-button" onClick={onOpenSources}>Browse sources</button>}
            {hasEvidence && <Check className="onboarding-step-check" aria-label="Ready" />}
          </li>
          <li data-ready="true">
            <span className="onboarding-step-icon"><MessageSquareText /></span>
            <div>
              <strong>Ask or run surveillance</strong>
              <p>Start with a question. Every answer keeps its sources, outputs, and gaps together.</p>
            </div>
          </li>
        </ol>

        <label className="quick-check-toggle">
          <input
            type="checkbox"
            checked={quickChecksEnabled}
            onChange={(event) => onQuickChecksChange(event.target.checked)}
          />
          <span><strong>Quick checks</strong><small>Run locally and remind me only when something needs attention.</small></span>
        </label>

        <footer>
          <button type="button" className="onboarding-skip" onClick={onSkip}>Skip</button>
          <button type="button" className="onboarding-primary" onClick={onDone}>Start using {PRODUCT_NAME} <ArrowRight /></button>
        </footer>
      </section>
    </div>
  );
}

function inferenceDetail(inference: InferenceStatus) {
  if (inference.state === 'ready') {
    return `${inference.providerLabel ?? 'Local provider'} · ${inference.model ?? 'Model ready'}`;
  }
  if (inference.state === 'checking') return 'Checking the configured model…';
  if (inference.state === 'unreachable' && inference.providerLabel?.toLowerCase().includes('lm studio')) {
    return `Open LM Studio, load ${inference.model ?? 'your model'}, then enable Start server in Developer.`;
  }
  if (inference.state === 'unreachable') {
    return `Start ${inference.providerLabel ?? 'the configured provider'} and load ${inference.model ?? 'your model'}.`;
  }
  if (inference.state === 'incompatible') return inference.message;
  return 'Connect LM Studio or Ollama for narration and model-assisted extraction.';
}
