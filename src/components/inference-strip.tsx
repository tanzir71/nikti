import { Button } from '@/ui';
import {
  BrainCircuit,
  Cloud,
  Download,
  RefreshCcw,
  TriangleAlert,
} from 'lucide-react';

import type { EgressSummary, InferenceStatus } from '@contracts/index';

interface InferenceStripProps {
  status: InferenceStatus;
  onRetry: () => void;
  onConfigure?: () => void;
  onExport: () => void;
  summary?: EgressSummary | null;
  notice?: string | null;
}

export function InferenceStrip({
  status,
  onRetry,
  onConfigure,
  onExport,
  summary,
  notice,
}: InferenceStripProps) {
  if (status.state === 'disabled' && !notice) return null;
  if (status.state === 'ready' && !status.egressActive && !notice) return null;
  const Icon = status.egressActive
    ? Cloud
    : status.state === 'unreachable' || status.state === 'incompatible'
      ? TriangleAlert
      : BrainCircuit;
  const provider = [status.providerLabel, status.model]
    .filter(Boolean)
    .join(' · ');
  return (
    <div
      className={`inference-strip ${status.state}${status.egressActive ? ' cloud' : ''}`}
      role={
        status.state === 'unreachable' || status.state === 'incompatible'
          ? 'alert'
          : 'status'
      }
      data-egress={status.egressActive ? 'cloud' : 'none'}
    >
      <Icon aria-hidden="true" />
      <div>
        <strong>
          {status.egressActive ? 'Cloud egress' : inferenceLabel(status)}
        </strong>
        <span>
          {notice ?? (
            <>
              {provider && `${provider} — `}
              {status.message}
            </>
          )}
          {status.egressActive && summary && (
            <>
              {' '}
              · {summary.runId ? 'This run' : 'All activity'}:{' '}
              {summary.completedCalls} completed, {summary.failedCalls} failed,{' '}
              {summary.inputTokens} in / {summary.outputTokens} out
              {summary.estimatedCostUsd
                ? `, est. $${summary.estimatedCostUsd}`
                : ', cost unavailable'}
            </>
          )}
        </span>
      </div>
      {status.egressActive && (
        <Button
          onClick={onExport}
          aria-label="Export cloud inference audit log"
        >
          <Download /> Export audit
        </Button>
      )}
      {(status.state === 'unreachable' || status.state === 'incompatible') &&
        status.providerLabel && (
          <Button
            onClick={onRetry}
            aria-label="Retry inference capability check"
          >
            <RefreshCcw /> Retry
          </Button>
        )}
      {(status.state === 'disabled' || status.state === 'incompatible') &&
        onConfigure && (
          <Button onClick={onConfigure} aria-label="Open model configuration">
            Configure
          </Button>
        )}
    </div>
  );
}

function inferenceLabel(status: InferenceStatus) {
  switch (status.state) {
    case 'checking':
      return 'Checking local inference';
    case 'ready':
      return 'Local inference ready';
    case 'unreachable':
      return 'Local inference unavailable';
    case 'incompatible':
      return 'Inference needs attention';
    case 'disabled':
      return 'Local model not configured';
  }
}
