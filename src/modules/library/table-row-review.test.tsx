import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { TableReader } from './table-reader';

it('cites the stored row by its original index and restores its position in an Excel range', async () => {
  const review = vi.fn(async () => undefined);
  const rows = ['100.0000', '120.5000'].map(value => [
    { value, across: 1, down: 1, heading: false },
  ]);
  render(
    <TableReader
      source="Forecast.xlsx · Results · B4:B5"
      hash={'a'.repeat(64)}
      evidence={{
        excel: { top: 3, left: 1 },
        tables: [{ caption: 'Results', rows }],
        partial: false,
      }}
      focus="pilot-row/0/1"
      review={review}
    />,
  );
  expect(screen.getByText('120.5000').closest('tr')).toHaveAttribute(
    'data-cited',
    'true',
  );
  fireEvent.change(screen.getByRole('searchbox'), {
    target: { value: '120.5000' },
  });
  fireEvent.click(
    screen.getByRole('button', { name: 'Review table 1, row 5 in a thread' }),
  );
  expect(review).toHaveBeenCalledWith(0, 1);
  await screen.findByText('1 matching cell');
});
