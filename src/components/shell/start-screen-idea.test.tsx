import type { InferenceStatus } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

import type { StartModel } from '@/lib/ipc';
import { StartScreen } from './app-shell';

vi.mock('@/lib/pdf', () => ({
  extractPdfText: vi.fn(),
  renderPdfPage: vi.fn(),
  evidenceOverlayStyle: vi.fn(),
}));

vi.mock('@/lib/ipc', async (importOriginal) => ({
  ...await importOriginal<typeof import('@/lib/ipc')>(),
  recordIdeaEvent: vi.fn().mockResolvedValue(undefined),
}));

it('opens local company idea details before offering a named research thread', async () => {
  const company = 'Al Yamamah Steel Industries Co.';
  const onStart = vi.fn().mockResolvedValue(undefined);
  const startModel: StartModel = {
    statusLine: { text: [{ kind: 'text', text: 'Local ideas are ready.' }], tone: 'calm' },
    notice: null,
    resume: null,
    ideas: {
      ideas: [{
        kind: 'idea',
        idea: {
          id: 'yamamah-idea',
          entity: { id: 'yamamah-steel', name: company, nameAr: null, sector: 'Steel', symbol: null, sample: false },
          reason: [{ kind: 'text', text: 'A local signal is available.' }],
          badge: 'your_work',
          primary: {
            id: 'yamamah-coverage',
            label: 'See what exists',
            detail: 'Show local signals.',
            category: 'explore',
            action: { kind: 'open', surface: { kind: 'coverage', entityId: 'yamamah-steel' } },
            readiness: { state: 'ready', expected: 'local details' },
            cost: 'instant',
            templateId: 'idea.coverage',
          },
          more: [],
          why: [{ family: 'Local data', text: 'Three disclosures indexed.', source: 'Local workspace', asOf: 1_791_091_200, private: true }],
          score: { trend: '0', data: '1', relation: '0', personal: '0', topicMatch: '0', total: '1' },
        },
      }],
      page: 0,
      hasMore: false,
      mix: 'work_only',
      computedAt: 1_791_091_200,
      sourcesAsOf: [],
    },
    moreWays: [],
    availability: { entityCount: 1, factCount: 0, documentCount: 3, offline: true },
    sample: { active: false, available: false },
    composerPlaceholder: 'Ask about a company',
  };

  render(<StartScreen
    loading={false}
    inference={{ state: 'ready', model: 'Test model' } as InferenceStatus}
    onStart={onStart}
    onOpenModel={vi.fn()}
    onOpenGuide={vi.fn()}
    onOpenSources={vi.fn()}
    onOpenIdeasSettings={vi.fn()}
    onResume={vi.fn()}
    guidedSurface={null}
    onOpenReport={vi.fn()}
    onOpenSample={vi.fn()}
    settingsRevision={0}
    initialStartModel={startModel}
  />);

  fireEvent.click(screen.getByText('Al Yamamah Steel Industries Co.').closest('button')!);
  expect(screen.getByText('Three disclosures indexed.')).toBeInTheDocument();
  expect(onStart).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole('button', { name: 'Open in a new thread' }));
  await waitFor(() => expect(onStart).toHaveBeenCalledWith(
    `Show what exists for ${company} and suggest the next useful check.`,
    [], false, 'view', null,
  ));
});
