import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { ReferenceAliasReview } from './reference-alias-review';
import { adoptReferenceAlias, listReferenceAliasCandidates, reviewReferenceAlias } from '@/lib/ipc';

const state = vi.hoisted(() => ({ status: 'pending' }));
vi.mock('@/lib/ipc', () => ({
  listReferenceAliasCandidates: vi.fn(async () => [{ id: 'candidate', entityId: 'LEI:verified', entityName: 'Published entity', alias: 'Published alias', sourceId: 'gleif', status: state.status, decidedBy: state.status === 'pending' ? null : 'local-user', decidedAt: null, citation: { documentId: 'public-doc', backendRecordId: 'record', page: 0, bbox: { x1: 0, y1: 0, x2: 0, y2: 0 }, recordAsOf: '2026-09-09T00:00:00Z' } }]),
  reviewReferenceAlias: vi.fn(async (_id: string, approve: boolean) => { state.status = approve ? 'approved' : 'rejected'; }),
  adoptReferenceAlias: vi.fn(async () => 'portfolio-company'),
  citationDetails: vi.fn(),
}));
beforeEach(() => { state.status = 'pending'; });
afterEach(() => { cleanup(); vi.clearAllMocks(); });

async function selectCandidate() {
  fireEvent.click(screen.getByText('Public alias review'));
  await screen.findByRole('option', { name: /Published alias/ });
  fireEvent.change(screen.getByLabelText('Alias candidate'), { target: { value: 'candidate' } });
}

it('requires a review reason and a separate action to adopt an approved alias', async () => {
  render(<ReferenceAliasReview layer="portfolio" onChanged={vi.fn()} />);
  expect(listReferenceAliasCandidates).not.toHaveBeenCalled();
  await selectCandidate();
  expect(screen.getByRole('button', { name: 'Approve public alias' })).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Alias review reason'), { target: { value: 'Checked original legal name' } });
  fireEvent.click(screen.getByRole('button', { name: 'Approve public alias' }));
  await screen.findByText('Public alias approved.');
  expect(reviewReferenceAlias).toHaveBeenCalledWith('candidate', true, 'Checked original legal name');
  expect(adoptReferenceAlias).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText('Alias review reason'), { target: { value: 'Use the reviewed portfolio link' } });
  await waitFor(() => expect(screen.getByRole('button', { name: 'Adopt linked portfolio alias' })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: 'Adopt linked portfolio alias' }));
  await screen.findByText('Alias adopted for portfolio-company. The analyst and reason are recorded.');
  expect(adoptReferenceAlias).toHaveBeenCalledWith('candidate', 'Use the reviewed portfolio link');
});

it('supports public-only rejection without showing a portfolio adoption action', async () => {
  render(<ReferenceAliasReview layer="public" onChanged={vi.fn()} />);
  await selectCandidate();
  expect(screen.queryByRole('button', { name: 'Adopt linked portfolio alias' })).toBeNull();
  fireEvent.change(screen.getByLabelText('Alias review reason'), { target: { value: 'Different legal identity' } });
  fireEvent.click(screen.getByRole('button', { name: 'Reject alias' }));
  await screen.findByText('Public alias rejected.');
  expect(reviewReferenceAlias).toHaveBeenCalledWith('candidate', false, 'Different legal identity');
});
