import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import type { InferenceStatus } from '@contracts/index';

import { InferenceStrip } from './inference-strip';

const base: InferenceStatus = {
  state: 'disabled',
  message: 'No language model is configured. Deterministic analysis and public data remain available.',
  providerLabel: null,
  providerTier: null,
  model: null,
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: ['narration'],
  contextLength: null,
  plainChatAvailable: false,
  jsonSchemaAvailable: false,
  toolCallingAvailable: false,
  toolCallShape: 'broken',
  checkedAt: null,
};

describe('InferenceStrip', () => {
  it('stays out of the conversation when local inference is healthy', () => {
    const { container } = render(
      <InferenceStrip
        status={{
          ...base,
          state: 'ready',
          providerLabel: 'LM Studio',
          providerTier: 'local',
          model: 'qwen/qwen3.5-9b',
          unavailableFeatures: [],
          checkedAt: 1,
        }}
        onRetry={() => undefined}
        onExport={() => undefined}
      />,
    );
    expect(container).toBeEmptyDOMElement();
  });

  it('stays quiet when the optional model has not been configured', () => {
    const { container } = render(
      <InferenceStrip
        status={base}
        onRetry={() => undefined}
        onExport={() => undefined}
      />,
    );
    expect(container).toBeEmptyDOMElement();
  });

  it('renders a persistent text egress warning for cloud providers', () => {
    const exportAudit = vi.fn();
    const { container } = render(
      <InferenceStrip
        status={{
          ...base,
          state: 'ready',
          providerLabel: 'OpenRouter',
          providerTier: 'cloud',
          model: 'qwen/test',
          egressActive: true,
          unavailableFeatures: [],
          checkedAt: 1,
        }}
        onRetry={() => undefined}
        onExport={exportAudit}
        summary={{
          runId: 'run-1',
          totalCalls: 2,
          completedCalls: 1,
          failedCalls: 1,
          inputTokens: 12,
          outputTokens: 4,
          estimatedCostUsd: '0.00042',
        }}
      />,
    );
    expect(screen.getByText('Cloud egress')).toBeInTheDocument();
    expect(container.firstChild).toHaveAttribute('data-egress', 'cloud');
    expect(
      screen.getByText(/This run: 1 completed, 1 failed, 12 in \/ 4 out, est\. \$0\.00042/),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /export cloud inference audit/i }));
    expect(exportAudit).toHaveBeenCalledOnce();
  });

  it('keeps unavailable local inference actionable without implying core failure', () => {
    const retry = vi.fn();
    render(
      <InferenceStrip
        status={{
          ...base,
          state: 'unreachable',
          providerLabel: 'LM Studio',
          providerTier: 'local',
          model: 'qwen-local',
        }}
        onRetry={retry}
        onExport={() => undefined}
      />,
    );
    expect(screen.getByRole('alert')).toHaveTextContent('Local inference unavailable');
    fireEvent.click(screen.getByRole('button', { name: /retry inference/i }));
    expect(retry).toHaveBeenCalledOnce();
  });
});
