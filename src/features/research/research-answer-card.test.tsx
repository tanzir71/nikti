import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { SavedResearchAnswer } from '@contracts/index';
import { buildResearchAnswer } from '@/lib/ipc';
import { ResearchAnswerCard } from './research-answer-card';

vi.mock('@/lib/ipc', () => ({ isDesktopRuntime: () => true, buildResearchAnswer: vi.fn(), authorizeResearchExport: vi.fn() }));
afterEach(() => { cleanup(); vi.resetAllMocks(); });
function record(): SavedResearchAnswer {
  return {
    id: 'answer', threadId: 'thread', blockId: 'block', createdAt: '2026-09-09T00:00:00Z', exportBlockReason: 'Resolve the cited disagreement before exporting.',
    answer: {
      question: { canonical: { command: 'financial_analysis', entity: 'ACME', period: null }, canonicalText: 'ACME FA', pipeline: [] },
      cells: [{ label: 'Revenue', value: '9007199254740993.001', unit: 'SAR', scale: 0, provenance: 'analyst', verdict: 'not_checked', citations: [] }],
      methodology: 'Exact saved evidence; no suite was executed.', table: null, chart: null, interpretation: null, receipt: null,
      integrity: { coverage: { total: 0, confirmed: 0, contradicted: 0, unsupported: 0, not_checked: 0 }, disagreements: 1, staleSources: 0, oldestSourceAsOf: null, blindSpots: [{ detector: 'coverage', reason: 'No saved suite', affected_entities: [] }] },
      fingerprint: { index_snapshot: 'sha256:answer', model: null, served_provider: null, provider_tier: null, prompts_version: 1, adapters: {}, backend_as_of: '2026-09-09T00:00:00Z' },
    },
  };
}
function open(container: HTMLElement) {
  const details = container.querySelector('details');
  if (!details) throw new Error('Research card missing');
  details.open = true; fireEvent(details, new Event('toggle'));
}
describe('research answer', () => {
  it('loads on expansion and shows exact values, missing checks, and export blocks', async () => {
    vi.mocked(buildResearchAnswer).mockResolvedValue(record());
    const { container } = render(<ResearchAnswerCard threadId="thread" blockId="block" />);
    expect(buildResearchAnswer).not.toHaveBeenCalled(); open(container);
    expect(await screen.findByText('Exact saved evidence; no suite was executed.')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('Resolve the cited disagreement');
    expect(screen.getByText('9007199254740993.001')).toBeInTheDocument();
    expect(screen.getByText('coverage: No saved suite')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Export HTML' })).not.toBeInTheDocument();
  });
  it('discards an old asynchronous answer after switching blocks', async () => {
    let finish: (value: SavedResearchAnswer) => void = () => { throw new Error('Pending call not assigned'); };
    vi.mocked(buildResearchAnswer).mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; })).mockRejectedValueOnce('Current answer unavailable');
    const { container, rerender } = render(<ResearchAnswerCard threadId="thread" blockId="old" />);
    open(container); await waitFor(() => expect(buildResearchAnswer).toHaveBeenCalled());
    rerender(<ResearchAnswerCard threadId="thread" blockId="new" />);
    expect(await screen.findByRole('alert')).toHaveTextContent('Current answer unavailable');
    await act(async () => finish(record()));
    expect(screen.queryByText('9007199254740993.001')).not.toBeInTheDocument();
  });
});
