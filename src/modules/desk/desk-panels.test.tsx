import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { Changes, WatchlistCard, TonightCard } from './desk-panels';
import type { DeskData } from './data';

const noChanges: DeskData = {
  companies: [],
  changes: [],
  schedule: [],
  claims: 0,
  workflows: 0,
  lastOpen: null,
  publicRequests: 0,
};

it('reserves Desk rows until the workspace has returned a real result', () => {
  const onRefresh = vi.fn();
  const onAdd = vi.fn();
  const onOpen = vi.fn();
  const panels = (state: {
    pending?: boolean;
    error?: string;
    data?: DeskData;
  }) => (
    <>
      <Changes
        {...state}
        onRefresh={onRefresh}
        onSample={vi.fn()}
        onSelect={vi.fn()}
        sample={false}
      />
      <WatchlistCard {...state} onOpen={onOpen} onAdd={onAdd} onAsk={vi.fn()} />
      <TonightCard {...state} onResume={vi.fn()} />
    </>
  );
  const { rerender } = render(panels({ pending: true }));
  expect(
    screen.getByRole('status', { name: 'Loading local changes' }),
  ).toBeInTheDocument();
  expect(screen.queryByText(/Nothing has changed/)).not.toBeInTheDocument();
  expect(screen.queryByText(/No runs scheduled/)).not.toBeInTheDocument();
  expect(screen.queryByText('Add companies')).not.toBeInTheDocument();
  rerender(panels({ error: 'Unavailable' }));
  expect(screen.queryByText('Explore the sample')).not.toBeInTheDocument();
  expect(screen.getByText('Schedule unavailable.')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Open watchlist' }));
  expect(onOpen).toHaveBeenCalledOnce();
  expect(onAdd).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  expect(onRefresh).toHaveBeenCalledOnce();
  rerender(panels({ data: noChanges }));
  expect(screen.getByText(/Nothing has changed/)).toBeInTheDocument();
  expect(screen.getByText(/No runs scheduled/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Add companies' }));
  expect(onAdd).toHaveBeenCalledOnce();
});
