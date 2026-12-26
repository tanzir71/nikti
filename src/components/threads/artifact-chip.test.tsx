import type { ArtifactSummary, FollowUp } from '@contracts/index';
import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import { ArtifactChip } from './artifact-chip';

const followUp: FollowUp = {
  id: 'memo',
  label: 'Turn this into a memo',
  detail: 'Create a deterministic document.',
  category: 'produce',
  action: {
    kind: 'compose_document',
    template: 'company_brief',
    scope: { kind: 'artifact', artifactId: 'artifact-1' },
    formats: ['pdf', 'docx'],
  },
  readiness: { state: 'ready', expected: 'one source record' },
  cost: 'local',
  templateId: 'skill.memo',
};

const ipc = vi.hoisted(() => ({
  getDocumentInfo: vi.fn(async () => null),
  getArtifactPreview: vi.fn(),
  planFollowUps: vi.fn(async () => [followUp]),
  reviseDocument: vi.fn(),
  isDesktopRuntime: vi.fn(() => false),
  recordFollowUpEvent: vi.fn(),
  runFollowUp: vi.fn(),
}));

vi.mock('@/lib/ipc', () => ipc);

const artifact: ArtifactSummary = {
  id: 'artifact-1',
  messageId: 'message-1',
  skillId: 'peer_comparison',
  kind: 'xlsx',
  title: 'Peer comparison',
  byteLen: 2048,
  gaps: [],
  createdAt: '2026-10-05T00:00:00Z',
};

describe('ArtifactChip', () => {
  it('offers typed next steps for a non-document skill result', async () => {
    render(
      <ArtifactChip
        threadId="thread-1"
        artifact={artifact}
        showFollowUps
        onOpen={vi.fn()}
      />,
    );

    expect(await screen.findByRole('button', { name: 'Turn this into a memo' })).toBeInTheDocument();
    expect(ipc.planFollowUps).toHaveBeenCalledWith('thread-1', {
      kind: 'artifact',
      artifactId: 'artifact-1',
    });
  });
});
