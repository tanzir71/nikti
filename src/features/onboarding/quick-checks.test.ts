import { describe, expect, it } from 'vitest';

import type { InferenceStatus, Readiness } from '@contracts/index';

import { quickCheckIssue } from './quick-checks';

const inference: InferenceStatus = {
  state: 'ready',
  message: 'Ready',
  providerLabel: 'LM Studio',
  providerTier: 'local',
  model: 'qwen-local',
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: [],
  contextLength: 32_768,
  plainChatAvailable: true,
  jsonSchemaAvailable: true,
  toolCallingAvailable: true,
  toolCallShape: 'openai',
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

describe('quickCheckIssue', () => {
  it('gives exact LM Studio recovery steps when the local server is down', () => {
    const issue = quickCheckIssue(readiness, { ...inference, state: 'unreachable' });
    expect(issue?.title).toBe('Start LM Studio');
    expect(issue?.detail).toContain('Start server in Developer');
    expect(issue?.action).toBe('retry_model');
  });

  it('does not nag when the optional model has never been configured', () => {
    expect(quickCheckIssue(readiness, {
      ...inference,
      state: 'disabled',
      providerLabel: null,
      model: null,
    })).toBeNull();
  });

  it('stays quiet when checked services are healthy', () => {
    expect(quickCheckIssue(readiness, inference)).toBeNull();
  });
  it('distinguishes a running server with a missing selected model', () => {
    const issue = quickCheckIssue(readiness, { ...inference, state: 'incompatible', model: 'qwen/qwen3.5-9b', message: 'configured model was not returned by /models' });
    expect(issue?.title).toBe('Load the selected model');
    expect(issue?.detail).toContain('qwen/qwen3.5-9b');
  });

});
