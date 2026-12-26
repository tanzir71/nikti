import type { ArtifactSummary, FollowUp } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';

import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

import { DocumentCard } from './document-card';

const artifact: ArtifactSummary = {
  id: '00000000-0000-4000-8000-000000000901',
  messageId: '00000000-0000-4000-8000-000000000902',
  skillId: 'integrity_review',
  kind: 'pdf',
  title: 'Example Meridian Materials — Integrity review',
  byteLen: 548_112,
  gaps: [],
  createdAt: '2026-10-04T09:15:00Z',
};

const followUps: FollowUp[] = [
  {
    id: 'story-deck',
    label: 'Switch to board deck',
    detail: 'Create a light-theme board presentation as a new immutable document version.',
    category: 'produce',
    action: { kind: 'revise_document', artifactId: artifact.id, change: { change: 'switch_template', template: 'board_deck' } },
    readiness: { state: 'ready', expected: 'new PPTX version' },
    cost: 'local',
    templateId: 'document.deck',
  },
  {
    id: 'story-citations',
    label: 'Check citations',
    detail: 'Run the deterministic citation audit over this document evidence scope.',
    category: 'verify',
    action: { kind: 'run_skill', skillId: 'citation_audit', request: 'Audit this document.', params: { artifactId: artifact.id } },
    readiness: { state: 'ready', expected: 'citation audit' },
    cost: 'local',
    templateId: 'document.citations',
  },
];

const onePixelPng = [137, 80, 78, 71, 13, 10, 26, 10];

function installDocumentHandlers(withFollowUps: boolean) {
  setTauriMockHandlers({
    get_document_info: () => ({
      artifactId: artifact.id,
      jobId: null,
      template: 'integrity_review',
      options: { paper: 'a4', language: 'en', deckTheme: 'light', classification: 'INTERNAL', includeAppendix: true, sample: true, depth: 'full', entityId: 'sample-meridian-materials', peers: [], periodStart: 'FY2022', periodEnd: 'FY2024' },
      version: 2,
      fingerprint: 'sha256:story-document',
      citationCount: 47,
      claimsDropped: 0,
      openQuestions: 3,
      pageCount: 29,
      compositionNotes: [],
      sections: [],
      versions: [],
    }),
    artifact_preview: () => onePixelPng,
    plan_follow_ups: () => withFollowUps ? followUps : [],
    revise_document: () => ({ ...artifact, id: '00000000-0000-4000-8000-000000000903' }),
  });
}

const meta = {
  title: 'Guided UX/Document card',
  component: DocumentCard,
  args: {
    artifact,
    threadId: '00000000-0000-4000-8000-000000000904',
    showFollowUps: false,
    onOpen: () => undefined,
  },
  decorators: [(Story, context) => {
    installDocumentHandlers(Boolean(context.args.showFollowUps));
    return <Story />;
  }],
} satisfies Meta<typeof DocumentCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const VerifiedOutput: Story = {};

export const WithNextSteps: Story = {
  args: { showFollowUps: true },
};
