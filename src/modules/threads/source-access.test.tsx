import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';
import { desktop, setPublicSourceEnabled } from '@/lib/ipc';
import { dispatchNext } from '@/components/follow-ups/next-action';
import { SourceAccess, ThreadSourceAccess } from './source-access';

vi.mock('@/lib/ipc', () => ({
  desktop: vi.fn(),
  setPublicSourceEnabled: vi.fn(),
}));
const news = {
  id: 'gdelt_doc',
  name: 'GDELT',
  hosts: ['api.gdeltproject.org'],
  license: 'Example',
  enabled: false,
};
beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(desktop).mockResolvedValue({ offline: true, sources: [news] });
  vi.mocked(setPublicSourceEnabled).mockResolvedValue(undefined);
});

it('opens the current thread’s local permission review without fetching or changing a preference', async () => {
  render(<ThreadSourceAccess threadId="current" sample={false} />);
  const action = { action: 'enable_source' as const, connectorId: news.id };
  act(() => dispatchNext(action, '', 'old'));
  expect(desktop).not.toHaveBeenCalled();
  act(() => dispatchNext(action, '', 'current'));
  expect(await screen.findByText('api.gdeltproject.org')).toBeInTheDocument();
  expect(screen.getByText(/Company name as a search term/)).toBeInTheDocument();
  expect(screen.getByText(/Offline mode stays on/)).toBeInTheDocument();
  expect(setPublicSourceEnabled).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  expect(setPublicSourceEnabled).not.toHaveBeenCalled();
  expect(desktop).toHaveBeenCalledOnce();
  expect(desktop).toHaveBeenCalledWith('device_network');
});

it('enables only the named source after review', async () => {
  render(<SourceAccess id={news.id} sample={false} close={vi.fn()} />);
  fireEvent.click(await screen.findByRole('button', { name: 'Enable source' }));
  expect(await screen.findByText(/No request was sent/)).toBeInTheDocument();
  expect(setPublicSourceEnabled).toHaveBeenCalledWith(news.id, true);
  expect(setPublicSourceEnabled).toHaveBeenCalledOnce();
  expect(desktop).toHaveBeenCalledOnce();
});

it('keeps sample threads isolated from primary device settings', () => {
  render(<SourceAccess id={news.id} sample close={vi.fn()} />);
  expect(
    screen.queryByRole('button', { name: 'Enable source' }),
  ).not.toBeInTheDocument();
  expect(desktop).not.toHaveBeenCalled();
});

it('shows the SEC requirement instead of granting access without a contact', async () => {
  vi.mocked(desktop).mockResolvedValue({
    contact: null,
    sources: [
      { ...news, id: 'sec_edgar', name: 'SEC EDGAR', hosts: ['data.sec.gov'] },
    ],
  });
  render(<SourceAccess id="sec_edgar" sample={false} close={vi.fn()} />);
  expect(
    await screen.findByText(/Add a contact for SEC EDGAR/),
  ).toBeInTheDocument();
  expect(
    screen.queryByRole('button', { name: 'Enable source' }),
  ).not.toBeInTheDocument();
});
