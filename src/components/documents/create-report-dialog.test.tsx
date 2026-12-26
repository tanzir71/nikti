import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { CreateReportDialog } from './create-report-dialog';

describe('CreateReportDialog', () => {
  it('shows the outline before returning a typed report request', () => {
    const onConfirm = vi.fn();
    render(<CreateReportDialog entityId="entity-acme" onClose={vi.fn()} onConfirm={onConfirm} />);
    expect(screen.getByText(/Show outline · 20–40 pages/)).toBeInTheDocument();
    expect(screen.getByRole('checkbox', { name: /Improve wording with the model · model not ready/ })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    expect(onConfirm).toHaveBeenCalledWith({ entityId: 'entity-acme', template: 'integrity_review', depth: 'full', format: 'pdf', language: 'en', paper: 'a4', classification: 'Internal', improveWording: false, peerIds: [], periodStart: null, periodEnd: null });
  });

  it('opens a real outline automatically when the plan contains a stub', async () => {
    const onPlan = vi.fn(async () => ({
      template: 'integrity_review' as const,
      depth: 'full' as const,
      estimatedPagesMin: 25,
      estimatedPagesMax: 35,
      ready: 1,
      partial: 0,
      stub: 1,
      fingerprint: 'plan-1',
      nodes: [{ id: 'summary', number: '1', title: 'Executive summary', state: 'stub' as const, producers: [], slotCount: 2, wouldContain: 'Summary', unlock: { kind: 'ask' as const, text: 'Attach the annual report', frame: null }, children: [] }],
    }));
    render(<CreateReportDialog entityId="entity-acme" onClose={vi.fn()} onConfirm={vi.fn()} onPlan={onPlan} />);
    await waitFor(() => expect(screen.getByText('1 Executive summary')).toBeInTheDocument());
    expect(screen.getByText(/1 sections · 1 not available/)).toBeInTheDocument();
    expect(screen.getByText('Attach the annual report')).toBeInTheDocument();
  });

  it('keeps enrichment opt-in and derives its ETA from planned slots', async () => {
    const onConfirm = vi.fn();
    const onPlan = vi.fn(async () => ({
      template: 'integrity_review' as const,
      depth: 'full' as const,
      estimatedPagesMin: 20,
      estimatedPagesMax: 40,
      ready: 1,
      partial: 0,
      stub: 0,
      fingerprint: 'plan-ready',
      nodes: [{ id: 'summary', number: '1', title: 'Executive summary', state: 'ready' as const, producers: [], slotCount: 2, wouldContain: 'Summary', unlock: null, children: [] }],
    }));
    render(<CreateReportDialog entityId="entity-acme" modelReady onClose={vi.fn()} onConfirm={onConfirm} onPlan={onPlan} />);

    const improve = await screen.findByRole('checkbox', { name: /Improve wording with the model · about 2 min/ });
    expect(improve).not.toBeChecked();
    fireEvent.click(improve);
    fireEvent.click(screen.getByRole('button', { name: 'Create' }));
    expect(onConfirm).toHaveBeenCalledWith(expect.objectContaining({ improveWording: true }));
  });
});
