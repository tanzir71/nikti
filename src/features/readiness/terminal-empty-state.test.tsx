import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { TerminalEmptyState } from './terminal-empty-state';
afterEach(cleanup);

it('turns a missing detection run into a detection action', () => {
  const onAction = vi.fn();
  render(<TerminalEmptyState output={{ columns: [], rows: [], rowCitations: [], message: 'No completed detection run', reason: 'No completed detection run for this thread.', nextAction: 'run_detection' }} onAction={onAction} />);
  expect(screen.getByRole('status')).toHaveTextContent('No completed detection run for this thread.');
  fireEvent.click(screen.getByRole('button', { name: 'Run detection' }));
  expect(onAction).toHaveBeenCalledWith('run_detection');
});

it('explains why legacy empty blocks need to be rerun', () => {
  render(<TerminalEmptyState output={{ columns: [], rows: [], rowCitations: [], message: '0 results' }} />);
  expect(screen.getByRole('status')).toHaveTextContent('predates readiness diagnostics');
  expect(screen.getByRole('status')).toHaveTextContent('Rerun');
});
