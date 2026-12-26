import type { Citation, EvidenceCard, GroundedAnswer } from '@contracts/index';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { cardIdentity } from '@/modules/threads/citations';
import { GroundedClaims } from './grounded-claims';

vi.mock('@/modules/claims/explain', () => ({
  ExplainDialog: ({ id, citation }: { id: string; citation: Citation }) => (
    <section role="dialog">
      {id} · {citation.documentId} · {citation.page}
    </section>
  ),
}));

const date = '2026-01-02T00:00:00Z';
const statement: EvidenceCard = {
  id: 'ledger:statement:disputed:assertion/revenue',
  kind: 'chunk',
  label: 'Revenue',
  summary: 'Management statement',
  values: { V1: '70 SAR', V3: 'FY2025' },
  citation: {
    backendRecordId: 'revenue',
    documentId: 'briefing',
    page: 3,
    bbox: { x1: 0, y1: 0, x2: 1, y2: 1 },
    recordAsOf: date,
  },
  asOf: date,
  seriesKey: null,
  confidence: 1,
  usedBy: [],
  sourceKind: 'local_document',
};
const filing: EvidenceCard = {
  ...statement,
  id: 'ledger:filing',
  kind: 'fact',
  values: { V2: '70 SAR', V3: 'FY2025' },
  citation: { ...statement.citation!, documentId: 'report', page: 27 },
};
const answer: GroundedAnswer = {
  cards: [statement, filing],
  claims: [
    {
      text: 'For {V3}, the statement gives {V1} and the filing reports {V2}.',
      figures: { ...statement.values, ...filing.values },
      cardIds: [statement.id, filing.id],
    },
  ],
  charts: [],
  unsupported: [],
  coverage: {
    cardsCited: 2,
    cardsOffered: 2,
    claimsAccepted: 1,
    claimsRejected: 0,
    rejectionReasons: [],
    chartHintOverridden: false,
  },
};

describe('Ledger citations', () => {
  it.each([
    [0, 'assertion/revenue · briefing · 3'],
    [1, 'record/revenue · report · 27'],
  ] as const)(
    'keeps the same amount linked to its own witness at position %i',
    (index, source) => {
      render(<GroundedClaims answer={answer} />);
      expect(screen.queryByRole('button', { name: 'FY2025' })).toBeNull();
      fireEvent.click(screen.getAllByRole('button', { name: '70 SAR' })[index]);
      expect(screen.getByRole('dialog')).toHaveTextContent(source);
    },
  );

  it('separates observations that have identical labels and amounts', () => {
    const id = cardIdentity(filing);
    expect(
      cardIdentity({
        ...filing,
        citation: { ...filing.citation!, backendRecordId: 'other' },
      }),
    ).not.toBe(id);
    expect(
      cardIdentity({
        ...filing,
        citation: { ...filing.citation!, recordAsOf: '2026-01-03T00:00:00Z' },
      }),
    ).not.toBe(id);
  });
});
