// Populated, fictional Library for frame 05. There are no local file handles,
// PDF requests or network sources in this example.
import { Library, type ShelfItem } from '@/modules/library/library';
import type { Freshness } from '@/modules/desk/data';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

type Card = [string, string, string, string];
const halden: Card[] = [
  [
    '+210 bps',
    'Gross margin, Q3 against Q3 a year earlier.',
    '10-Q, Q3 FY26',
    'filing',
  ],
  [
    '$14.2M',
    'Depreciation cut by a longer useful life for tractors.',
    '10-Q, note 4',
    'filing',
  ],
  [
    '4 of 5',
    'Questions answered by investor relations.',
    'Call, 23 Dec',
    'call',
  ],
  ['+18%', 'Receivables, against revenue up 7%.', 'XBRL facts', 'data'],
  [
    '“pricing”',
    'The reason the CEO gave for the margin gain.',
    'Q3 call transcript',
    'transcript',
  ],
];
const corvane: Card[] = [
  [
    '8-K',
    'Auditor dismissed on 22 Dec. No disagreements reported.',
    '8-K, item 4.01',
    'filing',
  ],
  [
    '17.9%',
    'Backlog growth, against the 18% in the deck.',
    '10-K backlog table',
    'filing',
  ],
  ['+31%', 'Inventory, while revenue grew 9%.', '10-Q, Q3 FY26', 'filing'],
  [
    '12',
    'Claims captured live from the Q3 webcast.',
    'Q3 call, live notes',
    'call',
  ],
  [
    '$212M',
    'Purchase commitments due within a year.',
    '10-K, note 11',
    'filing',
  ],
];
const macro: Card[] = [
  [
    '1.0412',
    'EUR to USD reference rate for 23 Dec.',
    'ECB reference rates',
    'data',
  ],
  [
    '2 lists',
    'OFAC and UN lists refreshed with no new matches.',
    'Sanctions lists',
    'data',
  ],
  ['3.1%', 'World growth forecast for 2027.', 'IMF DataMapper', 'data'],
  [
    '185',
    'Legal entities linked to watchlist companies.',
    'GLEIF hierarchy',
    'data',
  ],
  ['41', 'Public requests made by last night’s sweep.', 'Egress log', 'data'],
];
const freshness: Record<string, Freshness> = Object.fromEntries(
  (['Current', 'Current', 'Current', 'Due', 'Late'] as const).map(
    (status, i) => [
      ['HFS', 'CRVN', 'MRDA', 'KSTL', 'LNDR'][i],
      {
        status,
        nextPeriod: '2026-09-30',
        expected: '2026-12-' + (29 - i),
        lagDays: 90 - i,
      },
    ],
  ),
);
function files() {
  const items: ShelfItem[] = [];
  const now = Math.floor(Date.now() / 1000);
  const snapshot = new Date().setHours(2, 14, 0, 0) / 1000;
  function add(
    companyId: string | null,
    company: string,
    cards: Card[],
    count: number,
    recent: number,
    missing: number,
  ) {
    for (let i = 0; i < count; i++) {
      const sequence = items.length;
      const archive = sequence - 384;
      const archiveKind =
        archive < 516
          ? 'filing'
          : archive < 663
            ? 'transcript'
            : archive < 670
              ? 'call'
              : 'upload';
      const [figure, sentence, title, kind] = cards[i] ?? [
        'FY' + (2025 - (i % 10)),
        'Saved financial statements and management commentary.',
        (companyId ?? 'Reference') + ' · Archive ' + (i + 1),
        !companyId ? 'data' : archive < 0 ? 'filing' : archiveKind,
      ];
      const origin = !companyId
        ? 'Public source'
        : ['upload', 'data'].includes(kind)
          ? 'Upload'
          : kind === 'call'
            ? 'Call'
            : 'Watched folder';
      const hasInsight = i < count - missing;
      items.push({
        id: 'story-file-' + sequence,
        companyId,
        company,
        title,
        kind,
        origin,
        period: null,
        opens: count - i,
        hash: 'fixture-' + sequence,
        page: hasInsight ? 1 : null,
        pages: null,
        bbox: null,
        added: !companyId
          ? snapshot - 8 * 86400 - i
          : i < recent
            ? now - i * 3600
            : now - (10 + i) * 86400,
        figure: hasInsight ? figure : null,
        sentence: hasInsight
          ? sentence
          : 'No headline figure could be tied to a page.',
        magnitude: hasInsight ? String(2000 - sequence) : null,
      });
    }
  }
  add('HFS', 'Halden Freight Systems', halden, 42, 3, 1);
  add('CRVN', 'Corvane Semiconductor', corvane, 58, 2, 3);
  add(null, 'Unassigned', macro, 284, 0, 0);
  add('MRDA', 'Meridia Health', [], 300, 15, 3);
  add('KSTL', 'Kestrel Payments', [], 300, 12, 8);
  add('LNDR', 'Lindra Retail', [], 300, 5, 10);
  return items;
}
export function libraryMocks() {
  const rows = files();
  const filters = new Map<string, unknown>();
  function passages(query: string, id?: string) {
    return rows
      .filter(f =>
        id
          ? f.id === id
          : (f.sentence + ' ' + f.title)
              .toLowerCase()
              .includes(query.toLowerCase()),
      )
      .slice(0, 20)
      .map(file => ({
        documentId: file.id,
        page: 1,
        bbox: null,
        text: file.sentence,
      }));
  }
  setTauriMockHandlers({
    shelf_list: () => rows,
    shelf_open: args => ({
      passages: passages('', (args as { id: string }).id),
      history: [],
    }),
    shelf_filters: args => {
      const { filter, save } = args as {
        filter: unknown;
        save: boolean | null;
      };
      const key = JSON.stringify(filter);
      if (save) filters.set(key, filter);
      if (save === false) filters.delete(key);
      return [...filters.values()].reverse();
    },
    shelf_search: args => passages((args as { query: string }).query),
    library_search: () => [],
    watch_folder_list: () => [],
    watch_receipts: () => [],
    shelf_import: () => {
      throw new Error('This example uses fictional files only.');
    },
  });
  return () => setTauriMockHandlers({});
}

export function LibraryFixture() {
  return (
    <Library
      freshness={freshness}
      notices={0}
      onActivity={() => {}}
      onRefresh={() => {}}
      onPlan={async () => {}}
      sources={false}
      sample={false}
    >
      <p className="table-note">This example uses fictional files only.</p>
    </Library>
  );
}
