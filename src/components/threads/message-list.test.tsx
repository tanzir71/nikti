import { PRODUCT_NAME } from '@/brand';
import type { ChartSpec, FollowUp, ThreadMessage } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { MessageList } from './message-list';

vi.mock('@/components/threads/thread-chart-block', () => ({
  ThreadChartBlock: ({ spec }: { spec: ChartSpec }) => (
    <div data-testid="stored-chart" data-chart-value={spec.series[0]?.points[0]?.y}>{spec.title}</div>
  ),
}));

function chart(id: string, value: string): ChartSpec {
  return {
    id,
    supersedes: null,
    kind: 'bar',
    title: `Stored ${id}`,
    subtitle: null,
    x: { id: 'period', label: 'Period', unit: null },
    y: [{ id: 'value', label: 'Value', unit: 'SAR' }],
    series: [{ id: 'value', label: 'Value', kindOverride: null, axis: 0, points: [{ x: 'FY2024', xOrdinal: 1, y: value, cardId: null }] }],
    annotations: [],
    palette: { name: 'default_workspace' },
    numberFormat: { unit: 'SAR', decimals: null, preserveExact: true },
    sourceNote: 'Stored with the turn',
    cardIds: [],
  };
}

function message(index: number): ThreadMessage {
  const stored = chart(`chart-${index}`, String(index * 100));
  return {
    id: `message-${index}`,
    threadId: 'thread-1',
    role: 'assistant',
    content: `Answer ${index}`,
    followUps: [],
    viaFollowUp: false,
    createdAt: '2026-08-12T00:00:00Z',
    grounding: {
      claims: [],
      cards: [],
      charts: [stored],
      unsupported: [],
      coverage: { cardsOffered: 0, cardsCited: 0, claimsAccepted: 0, claimsRejected: 0, rejectionReasons: [], chartHintOverridden: false },
    },
  };
}

const followUp = {
  id: 'next-1',
  label: `Show what ${PRODUCT_NAME} can reach now`,
  detail: 'Open coverage.',
  category: 'explore',
  action: { kind: 'open', surface: { kind: 'coverage', entityId: null } },
  readiness: { state: 'ready', expected: null },
  cost: 'instant',
  templateId: 'floor.coverage',
} satisfies FollowUp;

describe('MessageList chart persistence', () => {
  it('keeps every turn chart mounted from its own stored spec', () => {
    render(
      <MessageList
        messages={[message(1), message(2), message(3)]}
        artifacts={[]}
        responding={false}
        progressDetail={null}
        warnings={{}}
        onRetry={vi.fn()}
        onEvidence={vi.fn()}
        onArtifact={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    expect(screen.getAllByTestId('stored-chart')).toHaveLength(3);
    expect(screen.getByText('Stored chart-1')).toHaveAttribute('data-chart-value', '100');
    expect(screen.getByText('Stored chart-3')).toHaveAttribute('data-chart-value', '300');
  });

  it('rehydrates the historical value rather than an unrelated current value', () => {
    const persisted = message(1);
    const currentDatabaseValue = '999';
    render(
      <MessageList
        messages={[persisted]}
        artifacts={[]}
        responding={false}
        progressDetail={null}
        warnings={{}}
        onRetry={vi.fn()}
        onEvidence={vi.fn()}
        onArtifact={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    expect(screen.getByTestId('stored-chart')).toHaveAttribute('data-chart-value', '100');
    expect(screen.getByTestId('stored-chart')).not.toHaveAttribute('data-chart-value', currentDatabaseValue);
  });

  it('renders streamed prose incrementally in the pending assistant turn', () => {
    render(
      <MessageList
        messages={[]}
        artifacts={[]}
        responding
        progressDetail="Streaming response"
        streamingContent="**Working capital** is streaming"
        warnings={{}}
        onRetry={vi.fn()}
        onEvidence={vi.fn()}
        onArtifact={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    expect(screen.getByText('Working capital')).toHaveProperty('tagName', 'STRONG');
    expect(screen.getByText('Streaming')).toBeInTheDocument();
  });

  it('sets automatic direction on user-authored text', () => {
    render(<MessageList messages={[{ ...message(1), role: 'user', content: 'شركة أرامكو', grounding: null }]} artifacts={[]} responding={false} progressDetail={null} warnings={{}} onRetry={vi.fn()} onEvidence={vi.fn()} onArtifact={vi.fn()} onArtifactsChanged={vi.fn()} />);
    expect(screen.getByText('شركة أرامكو')).toHaveAttribute('dir', 'auto');
  });

  it('offers a jump when the latest next steps are below the viewport', async () => {
    const scrollIntoView = vi.fn();
    const original = HTMLElement.prototype.scrollIntoView;
    HTMLElement.prototype.scrollIntoView = scrollIntoView;
    const bounds = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function getBounds(this: HTMLElement) {
      const below = this.classList.contains('follow-up-bar');
      return {
        x: 0, y: below ? 900 : 0, top: below ? 900 : 0, right: 100,
        bottom: below ? 940 : 100, left: 0, width: 100, height: below ? 40 : 100,
        toJSON: () => ({}),
      };
    });
    render(<MessageList messages={[{ ...message(1), followUps: [followUp] }]} artifacts={[]} responding={false} progressDetail={null} warnings={{}} onRetry={vi.fn()} onEvidence={vi.fn()} onArtifact={vi.fn()} onArtifactsChanged={vi.fn()} />);

    const jump = await screen.findByRole('button', { name: 'Next steps ↓' });
    fireEvent.click(jump);
    await waitFor(() => expect(scrollIntoView).toHaveBeenCalledWith({ behavior: 'smooth', block: 'end' }));
    bounds.mockRestore();
    HTMLElement.prototype.scrollIntoView = original;
  });
});
