import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { GovernmentCoverage } from './government-coverage';
import * as ipc from '@/lib/ipc';
vi.mock('@/lib/ipc', () => ({ getGovernmentCoverage: vi.fn(), getGovernmentDiscoveryJobs: vi.fn(), controlGovernmentDiscovery: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
beforeEach(() => {
  vi.mocked(ipc.getGovernmentCoverage).mockResolvedValue({ directoryComplete: false, expectedEntities: 363, directoryMessage: 'Recorded access gap', publishers: [{ id: 'moh', nameEn: 'Ministry of Health', nameAr: 'وزارة الصحة', kind: 'ministry', parentId: null, hosts: ['www.moh.gov.sa'], topics: ['health'], routes: [{ kind: 'page', url: 'https://www.moh.gov.sa/', note: null }], evidenceUrl: 'https://www.hrsd.gov.sa/', verifiedAt: '2026-10-06', state: 'partial', lastAttemptAt: null, lastSuccessAt: null, message: null, findings: ['Parent organisation not yet verified'], paused: false, pending: 3, datasets: 0, publications: 0 }] });
  vi.mocked(ipc.getGovernmentDiscoveryJobs).mockImplementation(async (publisherId, offset = 0) => ({ publisherId, offset, generation: 2, paused: false, pending: 3, running: 0, completed: 1, failed: 1, total: 12, attempts: [{ id: offset + 1, url: 'https://www.moh.gov.sa/archive?page=2', generation: 2, startedAt: '2026-10-06', finishedAt: '2026-10-06', outcome: 'deferred', message: 'Session deadline reached; route retained for resumption' }] }));
});
it('shows honest checkpoint status and paginated attempt evidence in Source settings', async () => {
  render(<GovernmentCoverage offline revision={0} />);
  fireEvent.click(await screen.findByText(/Government publisher coverage/));
  fireEvent.click(await screen.findByRole('button', { name: 'Discovery details' }));
  await screen.findByText(/3 pending · 0 active · 1 completed · 1 failed listings/);
  expect(screen.getByText(/route retained for resumption/)).toBeInTheDocument();
  expect(screen.getByText(/National directory coverage is incomplete/)).toBeInTheDocument();
  expect(screen.getByText('Unresolved finding: Parent organisation not yet verified')).toBeInTheDocument();
  fireEvent.click(screen.getByRole('button', { name: 'Next' }));
  await waitFor(() => expect(ipc.getGovernmentDiscoveryJobs).toHaveBeenLastCalledWith('moh', 10));
  expect(screen.getByRole('button', { name: 'Refresh publisher' })).toBeDisabled();
  fireEvent.click(screen.getByRole('button', { name: 'Pause' }));
  await waitFor(() => expect(ipc.controlGovernmentDiscovery).toHaveBeenCalledWith('moh', 'pause'));
});
