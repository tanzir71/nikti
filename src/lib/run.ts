import { z } from 'zod';

import type { BlindSpot, PersistedRun, PreflightSummary } from '@contracts/index';

const preflightSchema = z.object({
  scope: z.string(),
  portfolioEntities: z.number().int().nonnegative(),
  indexedEntities: z.number().int().nonnegative(),
  missingFilings: z.array(z.string()),
  unresolvedAliases: z.number().int().nonnegative(),
  unresolvedAliasNames: z.array(z.string()).default([]),
  graphEdges: z.number().int().nonnegative(),
  relationshipTypes: z.number().int().nonnegative(),
  factRecords: z.number().int().nonnegative(),
  warnings: z.array(z.string()),
  backendAsOf: z.string(),
});

const blindSpotSchema = z.object({
  detector: z.string(),
  reason: z.string(),
  affected_entities: z.array(z.string()),
});

const detectionSchema = z.object({
  blindSpots: z.array(blindSpotSchema),
});

export function preflightFromRun(run: PersistedRun | null): PreflightSummary | null {
  const output = run?.steps.find((step) => step.kind === 'preflight')?.output;
  const parsed = preflightSchema.safeParse(output);
  return parsed.success ? parsed.data : null;
}

export function blindSpotsFromRun(run: PersistedRun | null): BlindSpot[] {
  const output = run?.steps.find((step) => step.kind === 'detect')?.output;
  const parsed = detectionSchema.safeParse(output);
  return parsed.success ? parsed.data.blindSpots : [];
}
