import type { ResearchCompanyPage } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { listResearchCompanies } from '@/lib/ipc';

import { PeerPickerDialog } from './peer-picker-dialog';

vi.mock('@/lib/ipc', () => ({ listResearchCompanies: vi.fn() }));

const page: ResearchCompanyPage = {
  total: 3,
  cached: 3,
  matched: 3,
  offset: 0,
  limit: 40,
  companies: [
    { id: 'primary', name: 'Meridian Materials', cached: true, status: 'ready', checkedAt: 1 },
    { id: 'peer-a', name: 'Harbor Aggregate', cached: true, status: 'ready', checkedAt: 1 },
    { id: 'peer-b', name: 'Cedar Concrete', cached: true, status: 'ready', checkedAt: 1 },
  ],
};

beforeEach(() => {
  vi.mocked(listResearchCompanies).mockReset();
  vi.mocked(listResearchCompanies).mockResolvedValue(page);
});

describe('PeerPickerDialog', () => {
  it('excludes the subject and unlocks the original action after two peers are selected', async () => {
    const onConfirm = vi.fn();
    render(<PeerPickerDialog entityId="primary" onClose={vi.fn()} onConfirm={onConfirm} />);

    expect(await screen.findByText('Harbor Aggregate')).toBeInTheDocument();
    expect(screen.queryByText('Meridian Materials')).not.toBeInTheDocument();
    const review = screen.getByRole('button', { name: 'Review plan' });
    expect(review).toBeDisabled();

    fireEvent.click(screen.getByRole('option', { name: /Harbor Aggregate/ }));
    fireEvent.click(screen.getByRole('option', { name: /Cedar Concrete/ }));
    expect(review).toBeEnabled();
    fireEvent.click(review);

    await waitFor(() => expect(onConfirm).toHaveBeenCalledWith([
      page.companies[1],
      page.companies[2],
    ]));
  });
});
