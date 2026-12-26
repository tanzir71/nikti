import type { Artifact, ArtifactSummary, EvidenceCard, GroundedAnswer, ThreadMessage } from '@contracts/index';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { WorkbenchPanel } from './workbench-panel';
import { aggregateCards, cardIdentity } from '@/modules/threads/citations';
import type { DocumentArtifactInfo } from '@/lib/ipc';

vi.mock('@/components/evidence/evidence-pdf-preview', () => ({
  EvidencePdfPreview: () => <div data-testid="pdf-preview" />,
}));

const ipc = vi.hoisted(() => ({
  getArtifact: vi.fn(),
  getDocumentInfo: vi.fn(async (): Promise<DocumentArtifactInfo | null> => null),
  planDocument: vi.fn(),
  createDocumentReport: vi.fn(),
}));

vi.mock('@/lib/ipc', () => ({
  getArtifact: ipc.getArtifact,
  getDocumentInfo: ipc.getDocumentInfo,
  getDocumentJob: vi.fn(),
  onDocumentProgress: vi.fn(async () => () => undefined),
  onDocumentProgressError: vi.fn(async () => () => undefined),
  cancelDocumentJob: vi.fn(),
  getDocumentParagraphDiff: vi.fn(),
  planDocument: ipc.planDocument,
  createDocumentReport: ipc.createDocumentReport,
  openArtifact: vi.fn(),
  saveArtifactAs: vi.fn(),
  regenerateArtifact: vi.fn(),
  reviseDocument: vi.fn(),
  refreshDocument: vi.fn(),
  deleteArtifact: vi.fn(),
}));

const card: EvidenceCard = {
  id: 'E1',
  kind: 'fact',
  label: 'ACME · revenue · FY2024',
  summary: 'ACME · revenue · FY{V2} · {V1}',
  values: { V1: '4,183,000 SAR', V2: '2024' },
  seriesKey: {
    entityId: 'acme',
    entityName: 'ACME',
    metric: 'revenue',
    period: 'FY2024',
    periodOrdinal: 1,
    unit: 'SAR',
  },
  citation: {
    documentId: 'doc-1',
    backendRecordId: 'record-1',
    page: 4,
    bbox: { x1: 1, y1: 2, x2: 3, y2: 4 },
    recordAsOf: '2026-03-11T00:00:00Z',
  },
  sourceKind: 'local_document',
  asOf: '2026-03-11T00:00:00Z',
  confidence: 1,
  usedBy: [],
};

const grounding: GroundedAnswer = {
  claims: [],
  cards: [card],
  charts: [],
  unsupported: [],
  coverage: {
    cardsOffered: 1,
    cardsCited: 1,
    claimsAccepted: 1,
    claimsRejected: 0,
    rejectionReasons: [],
    chartHintOverridden: false,
  },
};

const artifactSummary: ArtifactSummary = {
  id: 'artifact-1',
  messageId: null,
  skillId: 'export_workbook',
  kind: 'xlsx',
  title: 'Exact export',
  byteLen: 2048,
  gaps: [{ key: 'peer-2', reason: 'No fact is available' }],
  createdAt: '2026-03-11T00:00:00Z',
};

const artifact: Artifact = {
  ...artifactSummary,
  threadId: 'thread-1',
  path: 'artifacts/thread-1/artifact-1/exact-export.xlsx',
  thumbnail: null,
  dataset: {
    columns: [{ id: 'value', label: 'Exact value', unit: null }],
    rows: [[{ kind: 'exact', value: '4,183,000 SAR', cardId: 'E1' }]],
    provenance: [card],
    gaps: [{ key: 'peer-2', reason: 'No fact is available' }],
    charts: [],
    computedAt: '2026-03-11T00:00:00Z',
    methodology: 'Exact local values only.',
  },
  plan: {
    id: 'plan-1',
    threadId: 'thread-1',
    skillId: 'export_workbook',
    request: 'Export exact values',
    summary: 'Export an XLSX',
    parameters: { request: 'Export exact values' },
    outputs: ['xlsx'],
    createdAt: '2026-03-11T00:00:00Z',
  },
};

function message(id: string): ThreadMessage {
  return {
    id,
    threadId: 'thread-1',
    role: 'assistant',
    content: 'Grounded response',
    grounding,
    followUps: [],
    viaFollowUp: false,
    createdAt: '2026-03-11T00:00:00Z',
  };
}

describe('WorkbenchPanel', () => {
  it('renders all three thread-level segments', () => {
    render(<WorkbenchPanel messages={[message('m1')]} artifacts={[]} selection={null} onSelect={vi.fn()} onClose={vi.fn()} onArtifactsChanged={vi.fn()} />);
    expect(screen.getByRole('button', { name: /evidence/i })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /outputs/i })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /coverage/i })).toBeInTheDocument();
  });

  it('deduplicates one source used in multiple turns and stays collapsed by default', () => {
    const onSelect = vi.fn();
    render(<WorkbenchPanel messages={[message('m1'), message('m2')]} artifacts={[]} selection={null} onSelect={onSelect} onClose={vi.fn()} onArtifactsChanged={vi.fn()} />);
    expect(screen.getAllByText('ACME · revenue · FY2024')).toHaveLength(1);
    expect(screen.getByText('2 turns')).toBeInTheDocument();
    expect(screen.queryByTestId('pdf-preview')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /ACME · revenue/ }));
    expect(onSelect).toHaveBeenCalledWith({ kind: 'card', cardId: cardIdentity(card) });
  });

  it('keeps a cited card compact until the reader opens its heading', () => {
    const onSelect = vi.fn();
    render(
      <WorkbenchPanel messages={[message('m1')]} artifacts={[]}
        selection={{ kind: 'card', cardId: cardIdentity(card), compact: true }}
        onSelect={onSelect} onClose={vi.fn()} onArtifactsChanged={vi.fn()} />
    );
    const heading = screen.getByRole('button', { name: /ACME · revenue/ });
    expect(heading).toHaveAttribute('aria-expanded', 'false');
    expect(heading.closest('article')).toHaveClass('cited');
    fireEvent.click(heading);
    expect(onSelect).toHaveBeenCalledWith({ kind: 'card', cardId: cardIdentity(card) });
  });

  it('keeps rejected evidence distinct from later citations and preserves turn numbers', () => {
    const messages: ThreadMessage[] = [
      { ...message('first'), grounding: null },
      { ...message('question'), role: 'user', grounding: null },
      {
        ...message('rejected'),
        grounding: {
          ...grounding,
          coverage: { ...grounding.coverage, cardsCited: 0, claimsAccepted: 0, claimsRejected: 1 },
        },
      },
      message('verified'),
    ];
    expect(aggregateCards(messages).cards[0]?.turns).toEqual([
      { id: 'rejected', number: 2, cited: false },
      { id: 'verified', number: 3, cited: true },
    ]);
    render(
      <WorkbenchPanel
        messages={messages}
        artifacts={[]}
        selection={{ kind: 'card', cardId: cardIdentity(card) }}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    expect(screen.getByText('Considered in').nextElementSibling).toHaveTextContent('turn 2');
    expect(screen.getByText('Cited in').nextElementSibling).toHaveTextContent('turn 3');
    expect(screen.queryByRole('button', { name: 'turn 1' })).toBeNull();
  });

  it('opens artifact data and routes exact cells back to evidence', async () => {
    ipc.getArtifact.mockResolvedValue(artifact);
    const onSelect = vi.fn();
    render(
      <WorkbenchPanel
        messages={[message('m1')]}
        artifacts={[artifactSummary]}
        selection={{ kind: 'artifact', artifactId: artifact.id, view: 'data' }}
        onSelect={onSelect}
        onClose={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    await waitFor(() => expect(screen.getByText('Exact local values only.')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: '4,183,000 SAR' }));
    expect(onSelect).toHaveBeenCalledWith({ kind: 'card', cardId: 'E1' });
    expect(screen.getByText(/No fact is available/)).toBeInTheDocument();
  });

  it('routes used-by artifact links through the shared selection model', () => {
    const onSelect = vi.fn();
    const usedGrounding = {
      ...grounding,
      cards: [{ ...card, usedBy: [artifactSummary.id] }],
    };
    const usedMessage = { ...message('m1'), grounding: usedGrounding };
    render(
      <WorkbenchPanel
        messages={[usedMessage]}
        artifacts={[artifactSummary]}
        selection={{ kind: 'card', cardId: card.id }}
        onSelect={onSelect}
        onClose={vi.fn()}
        onArtifactsChanged={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: artifactSummary.title }));
    expect(onSelect).toHaveBeenCalledWith({ kind: 'artifact', artifactId: artifactSummary.id, view: 'preview' });
  });

  it('shows the document outline and plans a long-form report before creation', async () => {
    const pdf = { ...artifact, kind: 'pdf' as const, path: 'artifacts/thread-1/artifact-1/report.pdf' };
    ipc.getArtifact.mockResolvedValue(pdf);
    ipc.getDocumentInfo.mockResolvedValueOnce({
      artifactId: pdf.id,
      jobId: null,
      template: 'investment_memo',
      options: { paper: 'a4', language: 'en', deckTheme: 'light', classification: 'Internal', includeAppendix: true, sample: false, depth: 'brief', entityId: null, peers: [], periodStart: null, periodEnd: null },
      version: 1,
      fingerprint: 'doc-fingerprint',
      citationCount: 1,
      claimsDropped: 0,
      openQuestions: 1,
      pageCount: 2,
      compositionNotes: [],
      sections: [{ number: '1', id: 'summary', title: 'Executive summary', state: 'filled', origin: 'deterministic', enrichable: true }],
      versions: [],
    });
    ipc.planDocument.mockResolvedValue({
      template: 'integrity_review', depth: 'full', estimatedPagesMin: 25, estimatedPagesMax: 35,
      ready: 1, partial: 0, stub: 1, fingerprint: 'plan-fingerprint',
      nodes: [{ id: 'summary', number: '1', title: 'Executive summary', state: 'ready', producers: [], slotCount: 2, wouldContain: 'Summary', unlock: null, children: [] }],
    });
    render(<WorkbenchPanel messages={[]} artifacts={[{ ...artifactSummary, kind: 'pdf' }]} selection={{ kind: 'artifact', artifactId: pdf.id, view: 'data' }} onSelect={vi.fn()} onClose={vi.fn()} onArtifactsChanged={vi.fn()} />);
    await waitFor(() => expect(screen.getByRole('complementary', { name: 'Document outline' })).toBeInTheDocument());
    expect(screen.getByText('1 Executive summary')).toBeInTheDocument();
    fireEvent.click(screen.getByText('Create detailed report'));
    await waitFor(() => expect(screen.getByText('Outline · 25–35 pages')).toBeInTheDocument());
    expect(screen.getByRole('button', { name: 'Create deterministic report' })).toBeEnabled();
  });

  it('aggregates claim, artifact, stale-source, and surveillance gaps', () => {
    const staleMessage = message('m1');
    staleMessage.grounding = {
      ...grounding,
      unsupported: ['Missing debt maturity schedule'],
      coverage: {
        ...grounding.coverage,
        claimsRejected: 2,
        rejectionReasons: ['claim text contained a figure', 'claim text contained a figure'],
      },
    };
    render(
      <WorkbenchPanel
        messages={[staleMessage]}
        artifacts={[artifactSummary]}
        blindSpots={[{ detector: 'coverage', reason: 'No filing', affected_entities: ['ACME'] }]}
        lastSyncedAt="2026-04-01T00:00:00Z"
        selection={null}
        onSelect={vi.fn()}
        onClose={vi.fn()}
        onArtifactsChanged={vi.fn()}
        onResync={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: /coverage/i }));
    expect(screen.getByText('Claims dropped').nextElementSibling).toHaveTextContent('2');
    expect(screen.getByText('Missing debt maturity schedule')).toBeInTheDocument();
    expect(screen.getByText('peer-2: No fact is available')).toBeInTheDocument();
    expect(screen.getByText('Stale sources')).toBeInTheDocument();
    expect(screen.getByText('coverage: No filing (ACME)')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Re-sync' })).toBeInTheDocument();
  });

  it('offers Browse skills from the exact Outputs empty state', () => {
    const onBrowseSkills = vi.fn();
    render(<WorkbenchPanel messages={[]} artifacts={[]} selection={null} onSelect={vi.fn()} onClose={vi.fn()} onArtifactsChanged={vi.fn()} onBrowseSkills={onBrowseSkills} />);
    fireEvent.click(screen.getByRole('button', { name: /outputs/i }));
    fireEvent.click(screen.getByRole('button', { name: 'Browse skills' }));
    expect(onBrowseSkills).toHaveBeenCalledOnce();
  });
});
