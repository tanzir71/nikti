import { appEvent } from '@/brand';
import type { ResearchCompanyPage } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { listResearchCompanies } from '@/lib/ipc';
import { CompanyCatalog } from './company-catalog';

vi.mock('@/lib/ipc', () => ({ listResearchCompanies: vi.fn() }));
const page: ResearchCompanyPage = { total: 395, cached: 26, matched: 395, offset: 0, limit: 20, companies: [{ id: 'ex', name: 'Example Holdings', cached: false, status: 'pending', checkedAt: null }] };
beforeEach(() => { vi.mocked(listResearchCompanies).mockReset(); vi.mocked(listResearchCompanies).mockResolvedValue(page); });

describe('Company catalog', () => {
  it('shows cache availability, paginates, and selects a company without sending a message', async () => {
    const prefill = vi.fn();
    window.addEventListener(appEvent('prefill-composer'), prefill);
    render(<CompanyCatalog />);
    await screen.findByText('Example Holdings');
    expect(screen.getByText('Not cached · awaiting sync')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /Example Holdings/ }));
    expect((prefill.mock.calls[0][0] as CustomEvent<string>).detail).toContain('Example Holdings');
    fireEvent.click(screen.getByRole('button', { name: 'Next' }));
    await waitFor(() => expect(listResearchCompanies).toHaveBeenLastCalledWith('', 20));
    window.removeEventListener(appEvent('prefill-composer'), prefill);
  });
  it('searches from page one and distinguishes no matches from an unavailable catalog', async () => {
    render(<CompanyCatalog />);
    await screen.findByText('Example Holdings');
    vi.mocked(listResearchCompanies).mockResolvedValue({ ...page, matched: 0, companies: [] });
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'unmatched' } });
    await screen.findByText('No companies match this search.');
    expect(listResearchCompanies).toHaveBeenLastCalledWith('unmatched', 0);
    vi.mocked(listResearchCompanies).mockRejectedValue(new Error('Workspace could not be opened'));
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'retry' } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Workspace could not be opened');
  });
});
