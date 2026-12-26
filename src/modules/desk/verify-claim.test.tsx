import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { desktop } from '@/lib/ipc';
import { VerifyClaim } from './verify-claim';

vi.mock('@/lib/ipc', () => ({ desktop: vi.fn() }));

const claim = {
  id: 'assertion/briefing',
  fingerprint: 'version-a',
  title: 'The annual report shows the same revenue.',
  company: 'Example Materials',
  period: 'FY2025',
  verdict: 'supported',
};
const ledger = { items: [claim], checkCount: 1 };

describe('Desk claim review', () => {
  it('opens the selected version and clears a search that misses', async () => {
    const onThread = vi.fn();
    const thread = { id: 'review' };
    vi.mocked(desktop)
      .mockResolvedValueOnce(ledger)
      .mockResolvedValueOnce(thread);
    render(
      <VerifyClaim onClose={vi.fn()} onCompose={vi.fn()} onThread={onThread} />,
    );
    const search = screen.getByRole('searchbox');
    fireEvent.change(search, { target: { value: 'unknown' } });
    expect(
      await screen.findByText('No claims match your search.'),
    ).toBeInTheDocument();
    fireEvent.change(search, { target: { value: 'fy2025' } });
    fireEvent.click(screen.getByRole('button', { name: /Example Materials/ }));
    expect(desktop).toHaveBeenCalledWith('review_claim_in_thread', {
      id: claim.id,
      fingerprint: claim.fingerprint,
    });
    await waitFor(() => expect(onThread).toHaveBeenCalledWith(thread));
  });

  it('keeps a changed claim open and reloads the evidence before retry', async () => {
    const onThread = vi.fn();
    const current = {
      ...claim,
      title: 'Updated wording',
      fingerprint: 'version-b',
    };
    vi.mocked(desktop)
      .mockResolvedValueOnce(ledger)
      .mockRejectedValueOnce(new Error('The evidence changed.'))
      .mockResolvedValueOnce({ items: [current], checkCount: 1 });
    render(
      <VerifyClaim onClose={vi.fn()} onCompose={vi.fn()} onThread={onThread} />,
    );
    fireEvent.click(
      await screen.findByRole('button', { name: /Example Materials/ }),
    );
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'The evidence changed.',
    );
    expect(await screen.findByText('Updated wording')).toBeInTheDocument();
    expect(onThread).not.toHaveBeenCalled();
  });

  it('keeps manual entry available in an empty workspace', async () => {
    const onCompose = vi.fn();
    vi.mocked(desktop).mockResolvedValueOnce({ items: [], checkCount: 1 });
    render(
      <VerifyClaim
        onClose={vi.fn()}
        onCompose={onCompose}
        onThread={vi.fn()}
      />,
    );
    expect(await screen.findByText(/No saved claims yet/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Type a new claim' }));
    expect(onCompose).toHaveBeenCalledOnce();
  });
});
