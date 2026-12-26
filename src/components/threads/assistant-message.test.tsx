import type { EvidenceCard, FetchReport, ThreadMessage } from '@contracts/index';
import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { AssistantMessage } from './assistant-message';

vi.mock('./company-catalog', () => ({ CompanyCatalog: () => <div>Searchable companies</div> }));

const message: ThreadMessage = { id: 'm', threadId: 't', role: 'assistant', content: 'A concise answer.', grounding: null, followUps: [], viaFollowUp: false, createdAt: '2026-10-01T00:00:00Z' };
const report: FetchReport = { frame: { intent: 'concept', entities: [], metrics: [], concepts: [], countries: [], periods: [], sources: ['local'], skill: null, confidence: .4 }, receipts: [], nextActions: [{ action: 'attach_filing' }], offline: false };
const card: EvidenceCard = { id: 'E3', kind: 'fact', sourceKind: 'local_document', label: 'Company · Reported / Investments || Associate / Profit for the year · FY2025', summary: 'Profit {V9} in {V10}', values: { V10: '2025', V9: '0.0000 SAR' }, seriesKey: { entityId: 'company', entityName: 'Company', metric: 'Reported / Investments || Associate / Profit for the year', period: 'FY2025', periodOrdinal: 1, unit: 'SAR' }, confidence: .99, asOf: '2026-10-01T00:00:00Z', citation: null, usedBy: [] };

describe('Assistant response hierarchy', () => {
  it('keeps general knowledge labeled and free of evidence-gap diagnostics after reload', () => {
    render(<AssistantMessage message={{ ...message, responseContext: { mode: 'general', discovery: null } }} fetchReport={report} />);
    expect(screen.getByText('General knowledge · uncited')).toBeInTheDocument();
    expect(screen.getByText('A concise answer.')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Evidence gap' })).not.toBeInTheDocument();
  });
  it('shows a real recovery action even if an older report classified the request as a concept', () => {
    const { container } = render(<AssistantMessage message={{ ...message, responseContext: { mode: 'research', discovery: null } }} fetchReport={report} />);
    expect(screen.getByRole('button', { name: /Attach a filing/ })).toBeInTheDocument();
    const details = container.querySelector('details');
    expect(details).not.toHaveAttribute('open');
    expect(container.querySelector('.markdown-message')?.compareDocumentPosition(details!)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });
  it('renders company discovery with the searchable catalog and no false evidence gap', () => {
    render(<AssistantMessage message={{ ...message, responseContext: { mode: 'discovery', discovery: 'companies' } }} fetchReport={report} />);
    expect(screen.getByText('Searchable companies')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Evidence gap' })).not.toBeInTheDocument();
  });
  it('reformats older fallback messages from their stored evidence instead of repeating raw paths', () => {
    const { container } = render(<AssistantMessage message={{ ...message, content: 'Legacy wall of text\n\nEvidence found:\nE3 · raw path', grounding: { claims: [], cards: [card], charts: [], unsupported: [], coverage: { cardsOffered: 1, cardsCited: 1, claimsAccepted: 0, claimsRejected: 1, rejectionReasons: ['Model output was unavailable'], chartHintOverridden: false } } }} fetchReport={report} />);
    expect(screen.getByRole('table')).toBeInTheDocument();
    expect(screen.getByText('0.0000 SAR')).toBeInTheDocument();
    expect(screen.queryByText(/Legacy wall of text/)).not.toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'Evidence gap' })).not.toBeInTheDocument();
    expect(container.querySelector('.markdown-message')).not.toBeInTheDocument();
    expect(screen.getByText('Answer verification details').closest('details')).not.toHaveAttribute('open');
  });
});
