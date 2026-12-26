import type { Meta, StoryObj } from '@storybook/react-vite';
import { fireEvent, within } from 'storybook/test';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import { Pilot } from './panel';

// This story ends at a local approval card. It cannot make a network request,
// start a voice session, or use a real register.
const url = 'https://filings.example.org/company/meridia-health';
const goal =
  'Get Meridia’s latest annual report from the filings register and compare it with last year’s.';
const links = [
  'Annual report 2026',
  'Quarterly report, Q3 2026',
  'Notice of change of auditor',
  'Quarterly report, Q2 2026',
  'Annual report 2025',
  'Quarterly report, Q3 2025',
].map((title, i) => ({
  title,
  filed: [
    '18 Dec 2026',
    '4 Nov 2026',
    '22 Oct 2026',
    '5 Aug 2026',
    '19 Dec 2025',
    '6 Nov 2025',
  ][i],
  size: ['4.2 MB', '1.9 MB', '0.2 MB', '1.8 MB', '3.9 MB', '1.7 MB'][i],
  url: url + '/' + (i === 0 ? 'annual-2026' : String(i)) + '.pdf',
}));
const meta = {
  component: Pilot,
  title: 'Guided UX/Pilot',
  parameters: { appFrame: true },
  args: { settings: () => {}, refresh: () => {}, openDocument: () => {} },
  beforeEach: () => {
    setTauriMockHandlers({
      voice_status: () => ({ ready: false }),
      pilot_options: () => ({ enabled: true, queue: [], sites: [] }),
      pilot_plan: () => ({
        id: 'preview',
        url,
        goal,
        selected: links[0].url,
        allowed: false,
        phase: 'download',
        comparisonRequested: true,
        events: [
          {
            action: 'read',
            result: 'Read the public page. Select a filing to continue.',
          },
        ],
        plan: [
          'Open the public register',
          'Find Meridia Health Corp',
          'Download the selected PDF',
          'Add it to the Library and read it',
          'Compare with the earlier filing in the Library',
        ],
        result: { links, source: url, heading: 'Meridia Health Corp' },
      }),
      pilot_decide: () => {
        throw new Error('This example cannot download files.');
      },
      pilot_pause: () => ({
        id: 'preview',
        url,
        goal,
        plan: [],
        events: [],
        phase: 'stopped',
      }),
    });
    return () => setTauriMockHandlers({});
  },
} satisfies Meta<typeof Pilot>;
export default meta;
type Story = StoryObj<typeof meta>;
async function openPlan(canvasElement: HTMLElement) {
  const doc = canvasElement.ownerDocument;
  doc.defaultView?.dispatchEvent(new Event('pilot-toggle'));
  const page = within(doc.body);
  fireEvent.change(await page.findByLabelText('What should Pilot retrieve?'), {
    target: { value: goal },
  });
  fireEvent.change(page.getByLabelText('Public page or PDF'), {
    target: { value: url },
  });
  fireEvent.click(page.getByRole('button', { name: 'Show plan' }));
  return page;
}
export const ReviewFiling: Story = {
  play: async ({ canvasElement }) => {
    const page = await openPlan(canvasElement);
    await page.findByRole('heading', { name: 'Download this file?' });
  },
};
export const ReviewFilingDark: Story = {
  ...ReviewFiling,
  globals: { theme: 'dark' },
};

export const FindAnnualReport: Story = {
  beforeEach: () => {
    const PDF = links[0];
    const ordered = [links[4], links[3], PDF, links[1], links[2], links[5]];
    const info = {
      id: 'find-annual',
      url,
      goal,
      allowed: false,
      events: [
        {
          action: 'read',
          result: 'Read the register. Select a link to continue.',
        },
      ],
      plan: [
        'Open the public register',
        'Find the document',
        'Download the selected PDF',
        'Add it to the Library and read it',
        'Compare with the earlier filing in the Library',
      ],
      comparisonRequested: true,
      result: {
        links: ordered,
        source: url,
        heading: 'Meridia Health Corp',
        suggestion: {
          index: 2,
          reason: 'Most recent filing date among matching reports on this page',
        },
      },
    };
    const choose = () => ({ ...info, phase: 'choose', selected: null });
    setTauriMockHandlers({
      voice_status: () => ({ ready: false }),
      pilot_options: () => ({ enabled: true, queue: [], sites: [] }),
      pilot_plan: choose,
      pilot_back: choose,
      pilot_choice: args => {
        const { index, reviewedUrl } = args as {
          index: number;
          reviewedUrl: string;
        };
        if (!ordered[index] || ordered[index].url !== reviewedUrl)
          throw new Error('Choose a displayed link.');
        return { ...info, phase: 'download', selected: reviewedUrl };
      },
      pilot_decide: () => {
        throw new Error('This example cannot download files.');
      },
      pilot_pause: () => ({ ...info, phase: 'stopped', selected: null }),
    });
    return () => setTauriMockHandlers({});
  },
  play: async ({ canvasElement }) => {
    const page = await openPlan(canvasElement);
    await page.findByRole('button', { name: 'Review PDF' });
  },
};
export const FindAnnualReportDark: Story = {
  ...FindAnnualReport,
  globals: { theme: 'dark' },
};

export const CompareFilings: Story = {
  beforeEach: () => {
    const current = {
      id: 'new',
      title: 'Annual report 2026.pdf',
      company: 'Meridia Health Corp',
      hash: 'b'.repeat(64),
      period: 'FY2026',
      pages: 56,
    };
    const earlier = {
      ...current,
      id: 'old',
      title: 'Annual report 2025.pdf',
      hash: 'a'.repeat(64),
      period: 'FY2025',
    };
    setTauriMockHandlers({
      voice_status: () => ({ ready: false }),
      pilot_options: () => ({
        enabled: true,
        queue: [],
        sites: [],
        comparisons: [{ id: 'example', title: current.title, at: 1798070400 }],
      }),
      pilot_reopen_comparison: () => ({
        id: 'example',
        phase: 'done',
        url,
        selected: links[0].url,
        goal,
        comparisonRequested: true,
        events: [{ action: 'download', result: 'Saved in your Library.' }],
        plan: [
          'Open the public register',
          'Find Meridia Health Corp',
          'Download the selected PDF',
          'Add it to the Library and read it',
          'Compare with the earlier filing in the Library',
        ],
        result: { documentId: current.id, source: links[0].url },
      }),
      pilot_prior_filings: () => ({
        current,
        choices: [earlier],
        more: false,
        selected: earlier.id,
      }),
      pilot_compare_filings: () => ({
        current,
        earlier,
        changes: [
          {
            page: 12,
            before: 'We operate two outpatient clinics in the region.',
            after: 'We operate three outpatient clinics in the region.',
          },
          {
            page: 18,
            before: 'The lease expires in December 2027.',
            after: 'The lease expires in December 2029.',
          },
        ],
        unread: [42],
        summary:
          'Compared indexed text by page. Changed pages 2 · Unreadable pairs 1',
      }),
    });
    return () => setTauriMockHandlers({});
  },
  play: async ({ canvasElement }) => {
    const doc = canvasElement.ownerDocument;
    doc.defaultView?.dispatchEvent(new Event('pilot-toggle'));
    const page = within(doc.body);
    fireEvent.click(await page.findByText('Recent filing comparisons'));
    fireEvent.click(
      await page.findByRole('button', { name: /Annual report 2026/ }),
    );
    await page.findByLabelText('Earlier PDF');
    fireEvent.click(page.getByRole('button', { name: 'Compare text' }));
    await page.findByRole('heading', { name: 'Filing comparison' });
  },
};
export const CompareFilingsDark: Story = {
  ...CompareFilings,
  globals: { theme: 'dark' },
};

export const ReviewSearch: Story = {
  beforeEach: () => {
    const action = 'https://filings.example.org/search';
    setTauriMockHandlers({
      voice_status: () => ({ ready: false }),
      pilot_options: () => ({
        enabled: true,
        queue: [],
        sites: ['filings.example.org'],
        previews: [
          { id: 'example', commandHash: 'f'.repeat(64), canReadPage: true },
        ],
      }),
      pilot_plan: () => ({
        id: 'preview',
        url: action + '?q=Meridia+Health',
        goal,
        allowed: true,
        phase: 'read',
        selected: null,
        events: [
          {
            action: 'select',
            result: 'Prepared a public search for review. Nothing sent.',
          },
        ],
        plan: [
          'Open the public register',
          'Find Meridia Health Corp',
          'Download the selected PDF',
          'Add it to the Library and read it',
        ],
        result: {
          links: [],
          source: url,
          search: { action, name: 'q' },
          pendingTerm: 'Meridia Health',
          sourceHash: 'a'.repeat(64),
        },
      }),
      pilot_decide: () => {
        throw new Error('This example cannot send a search.');
      },
      pilot_pause: () => ({
        id: 'preview',
        url,
        goal,
        plan: [],
        events: [],
        phase: 'stopped',
      }),
    });
    return () => setTauriMockHandlers({});
  },
  play: async ({ canvasElement }) => {
    const page = await openPlan(canvasElement);
    await page.findByRole('heading', { name: 'Send this public search?' });
  },
};

function excelReview(image: boolean, scroll = false): Story {
  return {
    beforeEach: () => {
      const selection = {
        title: 'Meridia.xlsx - Excel',
        sheet: 'Revenue',
        range: 'B4:E9',
        image,
        scroll,
      };
      setTauriMockHandlers({
        voice_status: () => ({ ready: false }),
        pilot_options: () => ({
          enabled: true,
          excel: true,
          queue: [],
          sites: [],
        }),
        pilot_sheet_plan: () => ({
          id: 'local-grid',
          goal: 'Import B4:E9 from the open Excel window.',
          url: 'spreadsheet:example',
          phase: 'read',
          plan: [
            'Check the Excel window and worksheet',
            ...(scroll ? ['Scroll the range into view if needed'] : []),
            image
              ? 'Read the cells twice and compare the image using Windows OCR'
              : 'Read the selected cells twice',
            image
              ? 'Save matching values and the range image in the Library'
              : 'Save matching values in the Library',
          ],
          result: { sheet: selection },
          events: [],
          selected: null,
          allowed: false,
          failures: 0,
        }),
        pilot_decide: () => {
          throw new Error('This example cannot read Excel.');
        },
        pilot_pause: () => ({
          id: 'local-grid',
          phase: 'stopped',
          plan: [],
          events: [],
        }),
      });
      return () => setTauriMockHandlers({});
    },
    play: async ({ canvasElement }) => {
      const doc = canvasElement.ownerDocument;
      doc.defaultView?.dispatchEvent(new Event('pilot-toggle'));
      const page = within(doc.body);
      fireEvent.click(await page.findByRole('button', { name: 'Excel range' }));
      fireEvent.change(page.getByLabelText('Exact Excel window title'), {
        target: { value: 'Meridia.xlsx - Excel' },
      });
      fireEvent.change(page.getByLabelText('Worksheet'), {
        target: { value: 'Revenue' },
      });
      fireEvent.change(page.getByLabelText('Cell range'), {
        target: { value: 'B4:E9' },
      });
      if (scroll)
        fireEvent.click(
          page.getByRole('checkbox', {
            name: 'Scroll to these cells if needed',
          }),
        );
      if (image)
        fireEvent.click(
          page.getByRole('checkbox', { name: 'Save an image of these cells' }),
        );
      fireEvent.click(page.getByRole('button', { name: 'Show plan' }));
      await page.findByRole('button', {
        name: scroll
          ? image
            ? 'Scroll, read and save image once'
            : 'Scroll and read once'
          : image
            ? 'Read and save image once'
            : 'Allow once',
      });
    },
  };
}
export const ReviewExcel: Story = excelReview(false);
export const ReviewExcelScroll: Story = excelReview(false, true);
export const ReviewExcelScrollAndImage: Story = excelReview(true, true);
export const ReviewRangeImage: Story = excelReview(true);
export const ReviewRangeImageDark: Story = {
  ...ReviewRangeImage,
  globals: { theme: 'dark' },
};
export const ReviewExcelDark: Story = {
  ...ReviewExcel,
  globals: { theme: 'dark' },
};
