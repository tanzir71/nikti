// Fictional frame 07. All records, hash labels and receipts stay in memory.
// No file picker, model, source retrieval or export can run in this story.
import { useState } from 'react';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import { Reports } from '@/modules/reports/reports';
import type { Report, ReportSection } from '@/modules/reports/paper';
import { reviewCards } from './review-fixture';
import { Dialog } from '@/ui';

const title = 'Halden Freight: margin review';
const createdAt = '2026-12-24T10:00:00.000Z';
const body = [
  [
    'Summary',
    'Gross margin rose 210 basis points in the third quarter. Management put the gain down to pricing. The quarterly filing shows that a longer useful life for tractors accounts for about 130 of those points, and price for about 60.',
  ],
  [
    'What the filings show',
    'From 1 July the company depreciates tractors over nine years instead of seven. The change lowered depreciation by $14.2M in the quarter. It does not change cash flow, and it will keep lifting reported margin for the next three quarters.',
  ],
  ['Peer comparison', ''],
  [
    'Open questions',
    'When the change was approved, and whether it covers trailers. A call to investor relations is planned for 26 December.',
  ],
  [
    'What management said',
    'Management attributed the increase in gross margin to pricing actions taken in the spring.',
  ],
  [
    'Margin bridge',
    'The filing separates the effect of depreciation from changes in freight rates.',
  ],
  ['Valuation effect', ''],
  [
    'Sources and receipt',
    'Each citation opens a saved source. The receipt identifies the version of the memo and its evidence.',
  ],
];
const references = [[0, 1, 2], [2, 3], [], [], [0], [1, 2], [], []];
const sections = body.map(
  ([title, text], i): ReportSection => ({
    id: 'section-' + i,
    title,
    number: String(i + 1),
    children: [],
    state: i === 2 ? 'partial' : i === 6 ? 'stub' : 'filled',
    blocks: text
      ? [
          {
            block: 'narrative_slot',
            content: { sentences: [{ text, insightIds: [String(i)] }] },
          },
        ]
      : [],
  }),
);
const sample: Report = {
  id: 'memo-3',
  title,
  threadId: 'demo',
  kind: 'pdf',
  createdAt,
  receipt: '4be177c092ad' + '0'.repeat(48) + 'e310',
  hashes: {
    1: '2ab4' + '0'.repeat(56) + '9dea',
    2: '9f2c' + '0'.repeat(56) + '41ab',
    3: '9f2c' + '0'.repeat(56) + '41ab',
    4: '1fe9' + '0'.repeat(56) + 'b7a1',
  },
  cards: reviewCards,
  trace: {
    figures: 23,
    traced: 23,
    statements: [
      [1, 'Management attributed the increase to pricing during the call.'],
    ],
    issues: [],
  },
  document: {
    template: 'investment_memo',
    masthead: {
      eyebrow: 'Investment memo',
      title: 'Halden Freight: the margin gain is mostly accounting',
      subtitle: '',
      status: 'draft_for_analyst_review',
    },
    verification: { figuresByModel: 0 },
    sections,
    insights: references.map((list, i) => ({
      id: String(i),
      cardIds: list.map(n => reviewCards[n].id),
    })),
    sources: reviewCards.map((card, i) => ({
      number: i + 1,
      label: card.label,
      documentTitle: [
        'Q3 FY26 call transcript',
        'Form 10-Q',
        'Form 10-Q',
        'XBRL company facts',
      ][i],
      locator: ['', 'MD&A, page 27', 'note 4, page 14', ''][i],
      cardId: card.id,
      retrievedAt: createdAt,
    })),
    gaps: [
      {
        item: 'Peer comparison',
        reason:
          'Two of four peers have no machine-readable note on useful lives.',
        resolve: 'Find their filings or leave this section out of the export.',
      },
      {
        item: 'Valuation effect',
        reason: 'No valuation assumptions have been supplied.',
        resolve: null,
      },
    ],
  },
};

export function reportMocks() {
  let latest = 3;
  const versions = new Map(
    [1, 2, 3].map(n => ['memo-' + n, { ...sample, id: 'memo-' + n }] as const),
  );
  const previewOnly = () => {
    throw new Error('This example cannot write files or run tools.');
  };
  setTauriMockHandlers({
    report_list: () =>
      [...versions.keys()]
        .reverse()
        .map((id, i) => ({
          id,
          title,
          version: latest - i,
          createdAt: Date.parse(createdAt) / 1000,
        })),
    report_detail: args =>
      versions.get((args as { artifactId: string }).artifactId),
    get_document_info: args => {
      const { artifactId } = args as { artifactId: string };
      return {
        artifactId,
        version: Number(artifactId.split('-')[1]),
        versions: [...versions.keys()]
          .reverse()
          .map((key, i) => ({
            artifactId: key,
            version: latest - i,
            kind: 'pdf',
          })),
      };
    },
    report_leave_out: args => {
      const { artifactId, nodeId } = args as {
        artifactId: string;
        nodeId: string;
      };
      const previous = versions.get(artifactId)!;
      const id = 'memo-' + ++latest;
      versions.set(id, {
        ...previous,
        id,
        document: {
          ...previous.document,
          sections: previous.document.sections.filter(
            section => section.id !== nodeId,
          ),
        },
      });
      return id;
    },
    verify_evidence_bundle: previewOnly,
    export_evidence_bundle: previewOnly,
    revise_document: previewOnly,
    save_artifact_as: previewOnly,
    get_document_paragraph_diff: previewOnly,
  });
  return () => setTauriMockHandlers({});
}

export function ReportFixture() {
  const [id, select] = useState<string | null>(sample.id);
  const [detail, show] = useState('');
  return (
    <>
      <Reports
        id={id}
        select={select}
        onAsk={show}
        onActivity={() => {}}
        modelReady={false}
        notices={0}
        create={() => show('New report')}
      />
      {detail && (
        <Dialog title={detail} onClose={() => show('')}>
          <p>This example only has the saved memo and its citations.</p>
        </Dialog>
      )}
    </>
  );
}
