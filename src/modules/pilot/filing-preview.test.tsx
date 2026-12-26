import { fireEvent, render, screen } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { FilingChoices, visibleFilings } from './filing-preview';

const links = ['2022', '2021', '2023', '2025', '2024', '2020'].map(year => ({
  title: 'Annual report ' + year,
  url: 'https://example.org/' + year + '.pdf',
  filed: '18 Dec ' + year,
  issuer: 'Meridia',
}));

it('preserves the original register index when filtering local results', () => {
  expect(visibleFilings(links, 'MERIDIA 2025')).toEqual([
    { link: links[3], index: 3 },
  ]);
  expect(visibleFilings(links, '2024.pdf')).toEqual([
    { link: links[4], index: 4 },
  ]);
  expect(visibleFilings(links, 'not on the page')).toEqual([]);
});

it('does not take a suggestion or a synthetic click as a choice or download approval', () => {
  const choose = vi.fn();
  const props = {
    links,
    filter: '',
    change: vi.fn(),
    busy: false,
    choose,
    hint: { index: 3, reason: 'Most recent filing date' },
  };
  const { rerender } = render(<FilingChoices {...props} />);
  fireEvent.click(screen.getByRole('button', { name: 'Review PDF' }));
  expect(choose).not.toHaveBeenCalled();
  expect(screen.queryByText('Allow once')).not.toBeInTheDocument();
  rerender(<FilingChoices {...props} filter="2023" />);
  expect(
    screen.queryByRole('button', { name: 'Review PDF' }),
  ).not.toBeInTheDocument();
  expect(screen.getByText('Annual report 2023')).toBeInTheDocument();
  rerender(<FilingChoices {...props} limited />);
  expect(
    screen.queryByRole('button', { name: 'Review PDF' }),
  ).not.toBeInTheDocument();
});
