import type { Finding } from '@contracts/index';
import { fireEvent, render, screen, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { listFindings } from '@/lib/ipc';
import { ReviewPanel } from './review-panel';

vi.mock('@/lib/ipc', () => ({
  listFindings: vi.fn(),
  listFindingNotes: vi.fn(async () => []),
  addFindingNote: vi.fn(),
}));

const citation = {
  backendRecordId: 'turnover',
  documentId: 'filing',
  page: 2,
  recordAsOf: '2026-09-30T00:00:00Z',
  bbox: { x1: 0, y1: 0, x2: 1, y2: 1 },
};
function finding(id: string, company: string): Finding {
  return {
    id,
    entities: [company],
    headline: 'Flag ' + id,
    rule: 'Source rule ' + id,
    fingerprint: company + '-revenue',
    severity: 'medium',
    detector: 'revenue',
    verdict: 'unsupported',
    lifecycle: 'new',
    metrics: {},
    interpretation: null,
    why_benign: [],
    weakest_link_confidence: 1,
    evidence: {
      columns: ['Total'],
      as_of: citation.recordAsOf,
      methodology: 'Reported total',
      first: {
        id,
        citation,
        cells: { Total: { citation, provenance: 'sourced', value: '50 SAR' } },
      },
      rest: [],
    },
  };
}
const props = {
  findings: [finding('one', 'A'), finding('two', 'B')],
  runId: 'new-run',
  labelFor: (f: Finding) => f.entities[0],
  onDismiss: vi.fn(async () => {}),
  onExplain: vi.fn(),
  onLatest: vi.fn(),
};

describe('Watchlist review from Desk', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('opens the matching evidence from the current sweep without loading it again', () => {
    render(
      <ReviewPanel
        {...props}
        target={{ runId: 'new-run', findingId: 'two', at: 42 }}
      />,
    );
    const first = screen.getAllByRole('article')[0];
    expect(within(first).getByText('Source rule two')).toBeInTheDocument();
    expect(screen.queryByText('Source rule one')).toBeNull();
    fireEvent.click(within(first).getByRole('button', { name: 'Trace value' }));
    expect(props.onExplain).toHaveBeenCalledWith('record/turnover', citation);
    expect(listFindings).not.toHaveBeenCalled();
  });

  it('shows a saved finding read-only when the same fingerprint recurs in another sweep', async () => {
    vi.mocked(listFindings).mockResolvedValueOnce([finding('old', 'A')]);
    render(
      <ReviewPanel
        {...props}
        target={{ runId: 'old-run', findingId: 'old', at: 20 }}
      />,
    );
    expect(await screen.findByText('Source rule old')).toBeInTheDocument();
    expect(listFindings).toHaveBeenCalledWith('old-run');
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
    expect(screen.queryByText('Flag one')).toBeNull();
    fireEvent.click(
      screen.getByRole('button', { name: 'Show latest findings' }),
    );
    expect(props.onLatest).toHaveBeenCalledOnce();
  });

  it('reports a missing alert without substituting the latest one', async () => {
    vi.mocked(listFindings).mockResolvedValueOnce([finding('another', 'A')]);
    render(
      <ReviewPanel
        {...props}
        target={{ runId: 'old-run', findingId: 'missing', at: 20 }}
      />,
    );
    expect(await screen.findByText('Finding unavailable')).toBeInTheDocument();
    expect(screen.queryByRole('article')).toBeNull();
  });

  it('filters open flags by the selected holding', () => {
    render(
      <ReviewPanel
        {...props}
        target={{
          runId: 'new-run',
          findingId: 'one',
          at: 42,
          holding: { id: 'A', name: 'Company A' },
        }}
      />,
    );
    expect(screen.getByText('Flag one')).toBeInTheDocument();
    expect(screen.queryByText('Flag two')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'All companies' }));
    expect(props.onLatest).toHaveBeenCalledOnce();
  });
});
