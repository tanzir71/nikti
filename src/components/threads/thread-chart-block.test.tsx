import { appEvent } from '@/brand';
import type { ChartSpec } from '@contracts/index';
import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ThreadChartBlock } from './thread-chart-block';

vi.mock('@/components/charts/chart', () => ({
  Chart: ({ spec }: { spec: ChartSpec }) => <div data-testid="live-chart">{spec.title}</div>,
}));

vi.mock('@/lib/ipc', () => ({ saveChartArtifact: vi.fn() }));

const spec: ChartSpec = {
  id: 'chart-1',
  supersedes: null,
  kind: 'line',
  title: 'Revenue trend',
  subtitle: null,
  x: { id: 'period', label: 'Period', unit: null },
  y: [{ id: 'value', label: 'Revenue', unit: 'SAR' }],
  series: [{
    id: 'revenue',
    label: 'Revenue',
    kindOverride: null,
    axis: 0,
    points: [
      { x: 'FY2023', xOrdinal: 1, y: '100', cardId: 'E1' },
      { x: 'FY2024', xOrdinal: 2, y: '125', cardId: 'E2' },
    ],
  }],
  annotations: [],
  palette: { name: 'default_workspace' },
  numberFormat: { unit: 'SAR', decimals: null, preserveExact: true },
  sourceNote: '2 verified sources',
  cardIds: ['E1', 'E2'],
};

let intersectionCallback: IntersectionObserverCallback | null = null;

class ObserverStub implements IntersectionObserver {
  readonly root = null;
  readonly rootMargin = '200% 0px';
  readonly scrollMargin = '0px';
  readonly thresholds = [0];

  constructor(callback: IntersectionObserverCallback) {
    intersectionCallback = callback;
  }

  disconnect = vi.fn();
  observe = vi.fn();
  takeRecords = vi.fn(() => []);
  unobserve = vi.fn();
}

beforeEach(() => {
  intersectionCallback = null;
  vi.stubGlobal('IntersectionObserver', ObserverStub);
});

afterEach(() => vi.unstubAllGlobals());

describe('ThreadChartBlock', () => {
  it('reserves its final height before Recharts mounts and keeps it after unmount', () => {
    const { container } = render(<ThreadChartBlock spec={spec} messageId="message-1" />);
    const block = container.querySelector<HTMLElement>('.thread-chart-block');
    expect(block).toHaveStyle({ minHeight: '304px' });
    expect(screen.queryByTestId('live-chart')).not.toBeInTheDocument();

    act(() => intersectionCallback?.([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver));
    expect(screen.getByTestId('live-chart')).toBeInTheDocument();

    act(() => intersectionCallback?.([{ isIntersecting: false } as IntersectionObserverEntry], {} as IntersectionObserver));
    expect(screen.queryByTestId('live-chart')).not.toBeInTheDocument();
    expect(block).toHaveStyle({ minHeight: '304px' });
  });

  it('leaves charts outside the 25-instance budget static until activated', () => {
    render(<ThreadChartBlock spec={spec} messageId="message-1" liveEligible={false} />);
    expect(screen.queryByTestId('live-chart')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Activate Revenue trend' }));
    expect(screen.getByTestId('live-chart')).toBeInTheDocument();
  });

  it('prefills a qualitative continuation through Refine', () => {
    const listener = vi.fn();
    window.addEventListener(appEvent('prefill-composer'), listener);
    render(<ThreadChartBlock spec={spec} messageId="message-1" />);
    fireEvent.click(screen.getByRole('button', { name: /Refine/ }));
    expect(listener).toHaveBeenCalledOnce();
    const event = listener.mock.calls[0][0] as CustomEvent<string>;
    expect(event.detail).toBe('Using the same series (Revenue), ');
    window.removeEventListener(appEvent('prefill-composer'), listener);
  });
});
