import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import type { Citation, Disagreement, FactClaim } from '@contracts/index';
import { traceValue } from '@/lib/ipc';
import { DisagreementCard } from './disagreement-card';

vi.mock('@/lib/ipc', () => ({ traceValue: vi.fn() }));
vi.mock('@/features/evidence/citation-evidence', () => ({ CitationEvidence: ({ citation }: { citation: Citation }) => <span>Evidence {citation.backendRecordId}</span> }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });
const cited = (id: string): Citation => ({ backendRecordId: id, documentId: `document:${id}`, page: 0, bbox: { x1: 0, y1: 0, x2: 0, y2: 0 }, recordAsOf: '2026-04-08T00:00:00Z' });
const claim = (id: string, currency: string, value: string): FactClaim => ({ id, entityId: 'entity', modelId: 'income_statement.revenue', period: '2026-04-01/2026-04-08', basis: 'consolidated', currency, restatementIndex: 0, value, unit: currency, scale: 0, sourceId: id, authority: 'primary', provenance: 'sourced', citation: cited(id), adapterId: id, adapterVersion: '1', fetchedAt: '2026-09-09T00:00:00Z', recordAsOf: '2026-04-08T00:00:00Z', extra: {} });
function review(): Disagreement {
  const left = claim('local_pdf', 'USD', '4.6393');
  const right = claim('sec_edgar', 'GBP', '3.4860412925');
  return { id: 'currency:evidence-binding', entityId: left.entityId, modelId: left.modelId, period: left.period, basis: left.basis, currency: 'EUR', claimIds: [left.id, right.id], spread: '-0.001', reason: 'Cited ECB period-average comparison', status: 'open', resolvedClaimId: null, decisionReason: null, decidedBy: null, decidedAt: null, firstSeenAt: left.fetchedAt, currencyComparison: { left, right, notCheckedReason: null, projection: { verdict: 'contradicted', leftEur: '4', rightEur: '4.001', delta: '-0.001', methodology: 'Arithmetic mean of every TARGET publication-day quote: 1.159825 USD/EUR and 0.8712925 GBP/EUR.', citations: [left.citation, right.citation, ...Array.from({ length: 8 }, (_, i) => cited(`rate-${i}`))] } } };
}
it('shows both original currencies, exact native projections and all rate citations without a trace fetch', () => {
  const onResolve = vi.fn();
  render(<DisagreementCard layer="portfolio" disagreement={review()} busy={false} onResolve={onResolve} onTrace={vi.fn()} />);
  expect(screen.getByText('4.6393')).toBeVisible();
  expect(screen.getByText('3.4860412925')).toBeVisible();
  const comparison = screen.getByRole('region', { name: 'Currency comparison' });
  expect(within(comparison).getByText('4.001')).toBeVisible();
  expect(within(comparison).getByText('-0.001')).toBeVisible();
  fireEvent.click(screen.getByText('FX methodology and 10 evidence records'));
  expect(within(comparison).getByText(/1.159825 USD\/EUR/)).toBeVisible();
  for (let i = 0; i < 8; i++) expect(within(comparison).getByText(`Evidence rate-${i}`)).toBeVisible();
  expect(traceValue).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText('Selected claim'), { target: { value: 'sec_edgar' } });
  fireEvent.change(screen.getByLabelText('Decision reason'), { target: { value: 'Reviewed both statements and ECB rates' } });
  fireEvent.click(screen.getByRole('button', { name: 'Record source selection' }));
  expect(onResolve).toHaveBeenCalledWith({ disagreementId: 'currency:evidence-binding', selectedClaimId: 'sec_edgar', reason: 'Reviewed both statements and ECB rates' });
});
it('allows only acknowledgement while rates are missing and clears selection for changed evidence', () => {
  const onResolve = vi.fn();
  const props = { layer: 'portfolio' as const, busy: false, onResolve, onTrace: vi.fn() };
  const view = render(<DisagreementCard {...props} disagreement={review()} />);
  fireEvent.change(screen.getByLabelText('Selected claim'), { target: { value: 'sec_edgar' } });
  fireEvent.change(screen.getByLabelText('Decision reason'), { target: { value: 'Prior review' } });
  view.rerender(<DisagreementCard {...props} disagreement={review()} />);
  expect(screen.getByLabelText('Selected claim')).toHaveValue('sec_edgar');
  expect(screen.getByLabelText('Decision reason')).toHaveValue('Prior review');
  const changed = review(); changed.id = 'currency:missing-rate';
  if (!changed.currencyComparison) throw new Error('Missing fixture comparison');
  changed.currencyComparison.projection = null; changed.currencyComparison.notCheckedReason = 'No cached ECB GBP/EUR reference rate for 2026-04-01';
  view.rerender(<DisagreementCard {...props} disagreement={changed} />);
  expect(screen.getByRole('status')).toHaveTextContent('No cached ECB GBP/EUR');
  expect(screen.getByLabelText('Selected claim')).toBeDisabled();
  expect(screen.getByLabelText('Selected claim')).toHaveValue('');
  expect(screen.getByLabelText('Decision reason')).toHaveValue('');
  for (const button of screen.getAllByRole('button', { name: 'Select this claim' })) expect(button).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Decision reason'), { target: { value: 'Acknowledged missing evidence' } });
  fireEvent.click(screen.getByRole('button', { name: 'Acknowledge difference' }));
  expect(onResolve).toHaveBeenCalledWith({ disagreementId: changed.id, selectedClaimId: null, reason: 'Acknowledged missing evidence' });
});
