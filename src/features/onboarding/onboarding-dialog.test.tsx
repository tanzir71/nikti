import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';

import type { InferenceStatus, Readiness } from '@contracts/index';

import { OnboardingDialog } from './onboarding-dialog';

afterEach(cleanup);

const inference: InferenceStatus = {
  state: 'unreachable',
  message: 'The configured model is not reachable.',
  providerLabel: 'LM Studio',
  providerTier: 'local',
  model: 'qwen-local',
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: ['narration'],
  contextLength: null,
  plainChatAvailable: false,
  jsonSchemaAvailable: false,
  toolCallingAvailable: false,
  toolCallShape: 'broken',
  checkedAt: 1,
};

const readiness: Readiness = {
  referenceHttpError: null,
  portfolioDatabase: { healthy: true, reason: null },
  referenceDatabase: { healthy: true, reason: null },
  entityCount: 0,
  factCount: 0,
  unmappedFactCount: 0,
  indexedDocumentCount: 0,
  lastSuccessfulSyncAsOf: null,
  lastCompletedDetectionRun: null,
  inference,
};

it('shows a concise skippable path and runs the relevant model check', () => {
  const recheck = vi.fn();
  const skip = vi.fn();
  const toggle = vi.fn();
  render(
    <OnboardingDialog
      readiness={readiness}
      inference={inference}
      checking={false}
      quickChecksEnabled
      onQuickChecksChange={toggle}
      onConfigureModel={() => undefined}
      onOpenSources={() => undefined}
      onRecheck={recheck}
      onDone={() => undefined}
      onSkip={skip}
    />,
  );

  expect(screen.getByRole('dialog')).toHaveTextContent('Ready in under a minute');
  expect(screen.getByRole('dialog')).toHaveTextContent('Open LM Studio');
  fireEvent.click(screen.getByRole('button', { name: 'Check again' }));
  expect(recheck).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole('checkbox'));
  expect(toggle).toHaveBeenCalledWith(false);
  fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
  expect(skip).toHaveBeenCalledOnce();
});
