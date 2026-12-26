import type { FactClaim, ValueTrace as TraceData } from '@contracts/index';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { IntegrityWorkbench } from './integrity-workbench';
import { runCheckSuite, syncPublicSource, traceValue } from '@/lib/ipc';

vi.mock('@/lib/ipc', () => ({
  isDesktopRuntime: () => true,
  listSuites: vi.fn(async () => [{ suiteVersion: 1, id: 'quarterly_close', title: 'Quarterly close', scope: { portfolio: 'core', periods: 4 }, checks: [], onUnmetRequirement: 'blind_spot' }]),
  checkCoverage: vi.fn(async () => ({ state: 'never_checked', coverage: { total: 0, confirmed: 0, contradicted: 0, unsupported: 0, not_checked: 0 }, checkedAt: null, snapshotFingerprint: null })),
  freshnessMap: vi.fn(async () => []), sourceMatrix: vi.fn(async () => []), listDisagreements: vi.fn(async () => []),
  runCheckSuite: vi.fn(async () => ({ status: 'completed', snapshotFingerprint: 'fixture-hash', outcome: { results: [{ checkId: 'statement_footing', family: 'internal_consistency', subject: { label: 'Revenue subtotal' }, verdict: 'contradicted', observed: '1,000.001', expected: '1,000.000', delta: '0.001', citations: [], notCheckedReason: null }] } })),
  syncPublicSource: vi.fn(async () => ({ claimCount: 0, check: { notCheckedReason: 'Network offline; no cached snapshot' } })),
  resolveDisagreement: vi.fn(), saveSuite: vi.fn(), traceValue: vi.fn(),
}));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it('requires explicit historical dates and sends the selected ECB currencies and offline choice', async () => {
  render(<IntegrityWorkbench scope="core" />);
  fireEvent.click(screen.getByRole('button', { name: 'sources' }));
  fireEvent.click(screen.getByLabelText('Historical rates'));
  expect(screen.getByRole('button', { name: 'Sync public source' })).toBeDisabled();
  fireEvent.change(screen.getByLabelText('Quote currencies'), { target: { value: 'USD,GBP' } });
  fireEvent.change(screen.getByLabelText('From'), { target: { value: '2026-04-01' } });
  fireEvent.change(screen.getByLabelText('Through'), { target: { value: '2026-04-08' } });
  fireEvent.click(screen.getByLabelText('Use offline cache'));
  fireEvent.click(screen.getByRole('button', { name: 'Sync public source' }));
  await waitFor(() => expect(syncPublicSource).toHaveBeenCalledWith('ecb_fx', { entity: 'USD,GBP', startDate: '2026-04-01', endDate: '2026-04-08', forceRefresh: false, offline: true }));
  await screen.findByText('Network offline; no cached snapshot');
  fireEvent.change(screen.getByLabelText('Public source'), { target: { value: 'sec_edgar' } });
  expect(screen.queryByLabelText('From')).not.toBeInTheDocument();
  fireEvent.change(screen.getByLabelText('Entity'), { target: { value: 'AAPL' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sync public source' }));
  await waitFor(() => expect(syncPublicSource).toHaveBeenLastCalledWith('sec_edgar', { entity: 'AAPL', forceRefresh: false, offline: true }));
});

it('runs the selected suite and renders exact values without rounding', async () => {
  render(<IntegrityWorkbench scope="core" />);
  await waitFor(() => expect(screen.getByRole('button', { name: 'Run checks' })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: 'Run checks' }));
  await waitFor(() => expect(screen.getByText('1,000.001')).toBeVisible());
  await waitFor(() => expect(screen.getByRole('button', { name: 'Run checks' })).toBeEnabled());
  expect(screen.getByText('0.001')).toBeVisible();
  expect(runCheckSuite).toHaveBeenCalledWith(expect.objectContaining({ id: 'quarterly_close' }), 'portfolio');
});

it('syncs public data without invoking portfolio setup and displays the failure reason', async () => {
  render(<IntegrityWorkbench scope="core" />);
  fireEvent.click(screen.getByRole('button', { name: 'sources' }));
  fireEvent.click(screen.getByRole('button', { name: 'Sync public source' }));
  expect(await screen.findByText('Network offline; no cached snapshot')).toBeVisible();
  expect(syncPublicSource).toHaveBeenCalledWith('ecb_fx', { entity: null, forceRefresh: true, offline: false });
});


const historicRun = '550e8400-e29b-41d4-a716-446655440000';
const otherRun = '550e8400-e29b-41d4-a716-446655440001';
function traceFixture(selected: string | null): TraceData {
  const claim: FactClaim = { id: 'claim:historic', entityId: 'acme', modelId: 'income_statement.revenue', period: 'FY2025', basis: 'consolidated', currency: 'USD', restatementIndex: 0, value: selected ? '1,000.00001' : '2,000.00002', unit: 'USD', scale: 0, sourceId: 'sec_edgar', authority: 'primary', provenance: 'sourced', adapterId: 'sec_edgar', adapterVersion: '1', fetchedAt: '2026-09-01T00:00:00Z', recordAsOf: '2026-08-31T00:00:00Z', extra: {}, citation: { documentId: 'source-document', backendRecordId: 'record', page: 1, bbox: { x1: 0, y1: 0, x2: 1, y2: 1 }, recordAsOf: '2026-08-31T00:00:00Z' } };
  return { claim, resolution: { entityId: claim.entityId, modelId: claim.modelId, period: claim.period, basis: claim.basis, currency: claim.currency, value: claim.value, unit: claim.unit, scale: claim.scale, method: 'single_source', claims: [claim], disagreement: null, decidedBy: null, decidedAt: null }, checkRunIds: [historicRun, otherRun], sourceUrl: null, ...(selected ? { selectedCheckRunId: selected, snapshotFingerprint: 'frozen-binding', snapshotScope: 'core' } : {}) };
}

it('traces a saved run, switches through history, and explicitly returns to current evidence', async () => {
  vi.mocked(traceValue).mockImplementation(async (_claim, _layer, run) => traceFixture(run ?? null));
  render(<IntegrityWorkbench scope="core" />);
  fireEvent.click(screen.getByRole('button', { name: 'trace' }));
  fireEvent.change(screen.getByLabelText('Claim identifier'), { target: { value: ' claim:historic ' } });
  fireEvent.change(screen.getByLabelText('Saved run (optional)'), { target: { value: ` ${historicRun} ` } });
  fireEvent.click(screen.getByRole('button', { name: 'Trace value' }));
  await waitFor(() => expect(traceValue).toHaveBeenLastCalledWith('claim:historic', 'portfolio', historicRun));
  expect(await screen.findByText(`Saved check ${historicRun}`)).toBeVisible();
  expect(screen.getByText('frozen-binding')).toBeVisible();
  expect(screen.getByText(/1,000\.00001 USD/u)).toBeVisible();
  await waitFor(() => expect(screen.getByRole('button', { name: `View run ${otherRun}` })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: `View run ${otherRun}` }));
  expect(await screen.findByText(`Saved check ${otherRun}`)).toBeVisible();
  await waitFor(() => expect(screen.getByRole('button', { name: 'Use current evidence' })).toBeEnabled());
  fireEvent.click(screen.getByRole('button', { name: 'Use current evidence' }));
  expect(await screen.findByText('Current source observations')).toBeVisible();
  expect(traceValue).toHaveBeenLastCalledWith('claim:historic', 'portfolio', null);
  expect(screen.getByLabelText('Saved run (optional)')).toHaveValue('');
});

it('does not display a trace response from the previous scope', async () => {
  let complete: ((value: TraceData) => void) | undefined;
  vi.mocked(traceValue).mockImplementationOnce(() => new Promise<TraceData>((resolve) => { complete = resolve; }));
  const view = render(<IntegrityWorkbench scope="core" />);
  fireEvent.click(screen.getByRole('button', { name: 'trace' }));
  fireEvent.change(screen.getByLabelText('Claim identifier'), { target: { value: 'claim:historic' } });
  fireEvent.click(screen.getByRole('button', { name: 'Trace value' }));
  await waitFor(() => expect(traceValue).toHaveBeenCalled());
  view.rerender(<IntegrityWorkbench scope="another-scope" />);
  await act(async () => complete?.(traceFixture(historicRun)));
  expect(screen.queryByText(`Saved check ${historicRun}`)).not.toBeInTheDocument();
  expect(screen.getByLabelText('Claim identifier')).toHaveValue('');
});
