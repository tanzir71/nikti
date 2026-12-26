import { appEvent } from '@/brand';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { FetchReport } from '@contracts/index';
import { GapCard } from './gap-card';

vi.mock('@/lib/ipc', () => ({ setPublicSourceEnabled: vi.fn(() => Promise.resolve()) }));

const report: FetchReport = {
  frame: { intent: 'lookup', entities: ['Aramco'], metrics: ['net_income'], concepts: [], periods: ['2024'], countries: [], skill: null, sources: ['local', 'sec_edgar'], confidence: 0.9 },
  receipts: [{ source: 'sec_edgar', status: 'empty', rows: 0, asOf: null, message: 'No matching filer', licence: 'Public domain', attribution: 'SEC' }],
  nextActions: [{ action: 'attach_filing' }, { action: 'import_workbook' }], offline: false,
};

describe('GapCard', () => {
  it('names planned and attempted sources and exposes concrete actions', () => {
    render(<GapCard report={report} />);
    expect(screen.getByText('Local evidence')).toBeInTheDocument();
    expect(screen.getByText('SEC EDGAR')).toBeInTheDocument();
    expect(screen.getAllByRole('button')).toHaveLength(2);
  });

  it('dispatches the attachment action to the composer', () => {
    const listener = vi.fn();
    window.addEventListener(appEvent('open-attachment'), listener);
    render(<GapCard report={report} />);
    fireEvent.click(screen.getByRole('button', { name: /attach a filing/i }));
    expect(listener).toHaveBeenCalledOnce();
    window.removeEventListener(appEvent('open-attachment'), listener);
  });

  it('does not claim evidence is empty when raw source records were actually returned', () => {
    render(<GapCard report={report} evidenceCount={12} />);
    expect(screen.queryByRole('region', { name: 'Evidence gap' })).not.toBeInTheDocument();
  });

  it('names an additional failed source without denying the available evidence', () => {
    render(<GapCard report={{ ...report, receipts: [...report.receipts, { source: 'gleif', status: 'failed', rows: 0, message: 'GLEIF could not be reached', asOf: null, licence: 'CC0', attribution: 'GLEIF' }] }} evidenceCount={12} />);
    expect(screen.getByText('Additional sources were unavailable')).toBeInTheDocument();
    expect(screen.getByText('GLEIF could not be reached')).toBeInTheDocument();
    expect(screen.queryByText('No supporting rows were returned')).not.toBeInTheDocument();
  });
});
