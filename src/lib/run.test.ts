import { describe, expect, it } from 'vitest';

import type { PersistedRun } from '@contracts/index';
import type { JsonValue } from '@contracts/serde_json/JsonValue';

import { blindSpotsFromRun, preflightFromRun } from './run';

function runWithPreflightOutput(output: JsonValue): PersistedRun {
  return {
    id: 'run-1',
    threadId: 'thread-1',
    status: 'running',
    scope: 'Northern Portfolio',
    fingerprint: {
      index_snapshot: 'index-1',
      model: null,
      served_provider: null,
      provider_tier: null,
      prompts_version: 1,
      adapters: {},
      backend_as_of: '2026-08-04T00:00:00Z',
    },
    coverage: {},
    partial: false,
    createdAt: '2026-08-04T00:00:00Z',
    completedAt: null,
    steps: [
      {
        id: 'step-1',
        runId: 'run-1',
        ordinal: 1,
        kind: 'preflight',
        status: 'completed',
        input: {},
        output,
        dependencies: ['scope'],
        progressCurrent: 1,
        progressTotal: 1,
        retryCount: 0,
        error: null,
        followUps: [],
        startedAt: '2026-08-04T00:00:00Z',
        completedAt: '2026-08-04T00:00:01Z',
      },
    ],
  };
}

describe('preflightFromRun', () => {
  it('returns validated measured coverage from the persisted preflight step', () => {
    const result = preflightFromRun(
      runWithPreflightOutput({
        scope: 'Northern Portfolio',
        portfolioEntities: 4,
        indexedEntities: 3,
        missingFilings: ['entity-4'],
        unresolvedAliases: 1,
        graphEdges: 12,
        relationshipTypes: 3,
        factRecords: 48,
        warnings: ['One filing is missing'],
        backendAsOf: '2026-08-04T00:00:00Z',
      }),
    );

    expect(result?.indexedEntities).toBe(3);
    expect(result?.missingFilings).toEqual(['entity-4']);
  });

  it('does not render malformed persisted output as measured coverage', () => {
    expect(
      preflightFromRun(runWithPreflightOutput({ indexedEntities: -1 })),
    ).toBeNull();
  });

  it('returns only schema-valid detector blind spots', () => {
    const run = runWithPreflightOutput({});
    run.steps[0] = {
      ...run.steps[0],
      kind: 'detect',
      output: {
        findings: [],
        blindSpots: [
          {
            detector: 'earnings_quality',
            reason: 'Two periods were unavailable',
            affected_entities: ['alpha'],
          },
        ],
        llmRequests: 0,
      },
    };
    expect(blindSpotsFromRun(run)).toEqual([
      {
        detector: 'earnings_quality',
        reason: 'Two periods were unavailable',
        affected_entities: ['alpha'],
      },
    ]);
  });
});
