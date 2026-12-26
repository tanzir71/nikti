import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import {
  getIdeaSettings,
  resetIdeaHistoryInfluence,
  restoreHiddenIdeaCompany,
  setIdeaPreference,
  startIdeaTrendRefresh,
} from '@/lib/ipc';
import { IdeasSettingsDialog } from './ideas-settings-dialog';

vi.mock('@/lib/ipc', () => ({
  getIdeaSettings: vi.fn(),
  resetIdeaHistoryInfluence: vi.fn(),
  restoreHiddenIdeaCompany: vi.fn(),
  setIdeaPreference: vi.fn(),
  startIdeaTrendRefresh: vi.fn(),
}));

const settings = {
  enabled: true,
  useHistory: true,
  useTrends: true,
  refreshOnLaunch: true,
  hiddenCompanies: [{ entityId: 'company-a', name: 'Company A', dismissedAt: 1_791_028_800 }],
};

describe('IdeasSettingsDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(getIdeaSettings).mockResolvedValue(settings);
    vi.mocked(setIdeaPreference).mockResolvedValue();
    vi.mocked(resetIdeaHistoryInfluence).mockResolvedValue();
    vi.mocked(restoreHiddenIdeaCompany).mockResolvedValue();
    vi.mocked(startIdeaTrendRefresh).mockResolvedValue(true);
  });

  it('updates idea controls, starts a manual refresh, and restores hidden companies', async () => {
    const changed = vi.fn();
    render(<IdeasSettingsDialog onClose={vi.fn()} onChanged={changed} />);

    const history = await screen.findByRole('checkbox', { name: /Use my work to suggest companies/u });
    fireEvent.click(history);
    await waitFor(() => expect(setIdeaPreference).toHaveBeenCalledWith('use_history', false));
    expect(changed).toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Refresh trends now' }));
    await waitFor(() => expect(startIdeaTrendRefresh).toHaveBeenCalledWith(true));
    expect(await screen.findByText('Trend refresh started in the background.')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Restore' }));
    await waitFor(() => expect(restoreHiddenIdeaCompany).toHaveBeenCalledWith('company-a'));
  });

  it('resets influence without describing history as deleted', async () => {
    render(<IdeasSettingsDialog onClose={vi.fn()} onChanged={vi.fn()} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Reset my history influence' }));
    await waitFor(() => expect(resetIdeaHistoryInfluence).toHaveBeenCalled());
    expect(await screen.findByText(/Earlier history is still stored locally/u)).toBeInTheDocument();
  });
});
