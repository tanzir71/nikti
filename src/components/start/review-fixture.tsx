// Story-only evidence for the two review frames in the handoff.
import { useState } from 'react';
import type {
  ChartSpec,
  EvidenceCard,
  ThreadMessage,
  ThreadSummary,
  FollowUp,
} from '@contracts/index';
import { cardIdentity } from '@/modules/threads/citations';
import { ThreadWorkspace } from '@/modules/threads/thread-workspace';
import type { EvidenceSelection } from '@/store/ui-store';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

const date = '2026-12-24T02:14:00.000Z';
const labels = [
  'Transcript 14:32 · CEO remarks',
  'MD&A · page 27',
  'Note 4, Property and equipment · page 14',
  'DepreciationDepletionAndAmortization',
];
const ids = ['ledger:statement:disputed', 'quarterly', 'depreciation', 'xbrl'];
export { cards as reviewCards };
const cards: EvidenceCard[] = [
  [
    'Q3 FY26 earnings call',
    '“Gross margin expanded 210 basis points, driven by the pricing actions we took in the spring.”',
  ],
  [
    'Form 10-Q, Q3 FY26',
    'Rate changes contributed $9.8M of the $34.1M increase in gross profit.',
  ],
  [
    'Form 10-Q, Q3 FY26',
    'Effective 1 July, the estimated useful life of tractors was revised from 7 to 9 years, reducing depreciation expense by $14.2M for the quarter.',
  ],
  [
    'XBRL company facts',
    'Q3 FY26 $61.8M against $74.9M a year earlier, with a larger fleet.',
  ],
].map(([label, summary], i) => ({
  id: ids[i],
  kind: i === 0 ? 'chunk' : 'fact',
  label,
  summary,
  values: {},
  seriesKey: null,
  sourceKind: i === 3 ? 'public_dataset' : 'local_document',
  citation: {
    documentId: 'example-' + i,
    backendRecordId: labels[i],
    page: [0, 27, 14, 0][i],
    bbox: { x1: 0, y1: 0, x2: 1, y2: 1 },
    recordAsOf: date,
  },
  asOf: date,
  confidence: 1,
  usedBy: [],
}));

const bridge: ChartSpec = {
  id: 'margin',
  kind: 'waterfall',
  title: 'Gross margin bridge, Q3 FY25 to Q3 FY26',
  subtitle: null,
  supersedes: null,
  x: { id: 'factor', label: 'Driver', unit: null },
  y: [{ id: 'change', label: 'Change', unit: 'bps' }],
  palette: { name: 'default' },
  numberFormat: { unit: 'Basis points', decimals: 0, preserveExact: true },
  sourceNote: 'Fictional filing and call',
  annotations: [],
  cardIds: ids.slice(0, 3),
  series: [
    {
      id: 'bridge',
      label: 'Margin',
      kindOverride: null,
      axis: 0,
      points: ['Price', 'Mix', 'Useful-life change, tractors', 'Total'].map(
        (x, index) => ({
          x,
          xOrdinal: index,
          y: ['+60', '+20', '+130', '+210'][index],
          cardId: ids[[1, 1, 2, 0][index]],
        }),
      ),
    },
  ],
};
const followUps: FollowUp[] = [
  'Compare depreciation policy with peers',
  'Trace $14.2M to the XBRL fact',
  'Add this to the investment memo',
].map((label, i) => ({
  label,
  id: 'example-' + i,
  detail: label,
  templateId: 'story.review.' + i,
  action: { kind: 'ask', text: label, frame: null },
  readiness: { state: 'ready', expected: null },
  cost: 'local',
  category: 'explore',
}));
const messages: ThreadMessage[] = [
  {
    id: 'question',
    threadId: '0',
    role: 'user',
    content:
      'On the Q3 call the CEO said gross margin grew 210 basis points on pricing. Is that what the 10-Q shows?',
    grounding: null,
    followUps: [],
    viaFollowUp: false,
    createdAt: date,
  },
  {
    id: 'review',
    threadId: '0',
    role: 'assistant',
    content: 'The change in useful life explains more than pricing.',
    grounding: {
      cards,
      charts: [bridge],
      claims: [
        {
          text: 'Gross margin rose from {V1} to {V2}, which is the {V3} basis points the CEO quoted.',
          cardIds: ids.slice(0, 2),
          figures: { V1: '31.4%', V2: '33.5%', V3: '210' },
        },
        {
          text: 'Price explains about {V1} of them. The 10-Q attributes {V2} of the {V3} rise in gross profit to rate changes.',
          cardIds: [ids[1]],
          figures: { V1: '60', V2: '$9.8M', V3: '$34.1M' },
        },
        {
          text: 'A change in the useful life of tractors, from {V1} to {V2} years, cut depreciation by {V3} in the quarter. That is about {V4} basis points on its own.',
          cardIds: ids.slice(2),
          figures: { V1: '7', V2: '9', V3: '$14.2M', V4: '130' },
        },
        {
          text: 'The call did not mention the accounting change.',
          cardIds: [ids[0]],
          figures: {},
        },
      ],
      unsupported: [
        'When the change was approved, and whether it also covers trailers. Neither the 10-Q nor the call says.',
      ],
      coverage: {
        cardsOffered: 4,
        cardsCited: 4,
        claimsAccepted: 4,
        claimsRejected: 0,
        rejectionReasons: [],
        chartHintOverridden: false,
      },
    },
    followUps,
    viaFollowUp: false,
    createdAt: '2026-12-24T02:14:11.000Z',
  },
];

// A tiny local, fictional PDF for the Note 4 card. Leave pages 1–13 blank
// so the reference uses the same page number and PDF path as a real review.
function noteFour() {
  const paragraphs = [
    'HALDEN FREIGHT SYSTEMS',
    'Fictional quarterly report   /   Q3 FY26',
    '',
    'Note 4. Property and equipment',
    '',
    'The company reviews the useful lives of its fleet each year.',
    'The review considers mileage, servicing and vehicle condition.',
    '',
    'The revised estimate applies to tractors in the current fleet.',
    'Depreciation continues on a straight-line basis.',
    '',
    'Change in accounting estimate',
    '',
    cards[2].summary,
    '',
    'The change is applied prospectively. Earlier reporting periods',
    'retain the estimates in force at the time.',
    '',
    'See also the operating results discussion in the quarterly report.',
  ];
  const lines = paragraphs.flatMap(
    text => text.match(/.{1,62}(?:\s|$)/g) ?? [''],
  );
  const stream = [
    'BT /F1 14 Tf 54 722 Td 25 TL',
    ...lines.map(
      line => '(' + line.trim().replace(/[\\()]/g, '\\$&') + ') Tj T*',
    ),
    'ET',
  ].join('\n');
  const pages = Array.from({ length: 14 }, (_, i) => i + 5);
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Count 14 /Kids [' +
      pages.map(n => n + ' 0 R').join(' ') +
      '] >>',
    '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
    '<< /Length ' + stream.length + ' >>\nstream\n' + stream + '\nendstream',
    ...pages.map(
      id =>
        '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] ' +
        '/Resources << /Font << /F1 3 0 R >> >> ' +
        (id === 18 ? '/Contents 4 0 R' : '') +
        ' >>',
    ),
  ];
  let pdf = '%PDF-1.4\n';
  const offsets = ['0000000000 65535 f \n'];
  for (const [i, object] of objects.entries()) {
    offsets.push(String(pdf.length).padStart(10, '0') + ' 00000 n \n');
    pdf += i + 1 + ' 0 obj\n' + object + '\nendobj\n';
  }
  const start = pdf.length;
  pdf +=
    'xref\n0 ' +
    offsets.length +
    '\n' +
    offsets.join('') +
    'trailer\n<< /Size ' +
    offsets.length +
    ' /Root 1 0 R >>\nstartxref\n' +
    start +
    '\n%%EOF\n';
  return new TextEncoder().encode(pdf);
}

export function reviewMocks() {
  const questions: string[] = [];
  const pdf = noteFour();
  const digest = globalThis.crypto?.subtle
    ?.digest('SHA-256', pdf)
    .then(bytes =>
      Array.from(new Uint8Array(bytes), b =>
        b.toString(16).padStart(2, '0'),
      ).join(''),
    );
  setTauriMockHandlers({
    read_evidence_pdf: args => {
      if ((args as { documentId: string }).documentId !== 'example-2')
        throw new Error('Only the fictional Note 4 page is available.');
      return Array.from(pdf);
    },
    thread_materials: async () => {
      const hash = await digest;
      return {
        questions: [...questions],
        files: Object.fromEntries(
          labels.map((name, i) => [
            'example-' + i,
            {
              name: i === 2 ? 'Note 4, Property and equipment' : name,
              origin: [
                'Call transcript',
                'SEC EDGAR',
                'SEC EDGAR',
                'data.sec.gov',
              ][i],
              hash: i === 2 ? (hash ?? '') : '',
              fetchedAt: Date.parse(date.slice(0, -1)) / 1000,
              attached: i === 0,
              pages: i === 2 ? 14 : 0,
              public: i > 0,
            },
          ]),
        ),
      };
    },
    add_call_question: args =>
      questions.push((args as { question: string }).question),
    get_thread_context: () => ({ latestResolution: null }),
    list_skills: () => [],
  });
  return () => setTauriMockHandlers({});
}
const idle = () => {};
const done = async () => {};
export function ReviewFixture({ thread }: { thread: ThreadSummary }) {
  const [open, setOpen] = useState(true);
  const [selection, select] = useState<EvidenceSelection | null>({
    kind: 'card',
    cardId: cardIdentity(cards[2]),
    compact: true,
  });
  return (
    <ThreadWorkspace
      thread={{ ...thread, period: 'HFS' }}
      onActivity={idle}
      onSearchFilings={idle}
      onCreateReport={idle}
      notices={0}
      modelReady
      run={null}
      findings={[]}
      blocks={[]}
      messages={messages}
      catalogueRoute={null}
      fetchReports={{}}
      artifacts={[]}
      responding={false}
      progressDetail={null}
      conversationWarnings={{}}
      paintDurations={{}}
      pinnedRefresh={null}
      promotedViews={[]}
      modelEdgeReviews={[]}
      promptViewPlan={null}
      evidenceOpen={open}
      onToggleEvidence={() => setOpen(!open)}
      onPreflight={idle}
      onDetect={idle}
      onReplay={idle}
      preflightRunning={false}
      detectionRunning={false}
      replayRunning={false}
      onBrowseSkills={idle}
      onRunSkill={idle}
      onSelectCatalogue={idle}
      onFetchCatalogue={idle}
      onExploreCatalogue={idle}
      onPin={idle}
      onComposerEntry={done}
      onCancelConversation={idle}
      onRetryMessage={idle}
      onPinBlock={idle}
      onPromoteBlock={idle}
      onReviewModelEdge={idle}
      onExport={idle}
      exportRunning={false}
      promotingBlockId={null}
      reviewingEdgeKey={null}
      exportNotice={null}
      evidenceSelection={selection}
      onSelectEvidence={value => {
        select(value);
        if (value) setOpen(true);
      }}
      onArtifactsChanged={idle}
      onDismissFinding={done}
    />
  );
}
