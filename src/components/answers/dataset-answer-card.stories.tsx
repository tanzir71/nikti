import type { DatasetAnswer } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { DatasetAnswerCard } from './dataset-answer-card';

const answer: DatasetAnswer = {
  publisherChain: 'SAMA via KAPSARC', stale: false, imported: false, exportAllowed: true, alsoPublishedBy: [],
  dataset: { datasetId: 'kapsarc:credit', sourceId: 'kapsarc', nativeId: 'credit', publisherId: 'sama', publisherNameEn: 'Saudi Central Bank (SAMA)', publisherNameAr: 'البنك المركزي السعودي', titleEn: 'Bank Credit by Economic Activity', titleAr: 'الائتمان المصرفي حسب النشاط الاقتصادي', descriptionEn: null, descriptionAr: null, categories: ['Finance'], tags: ['credit'], frequency: 'monthly', timeCoverage: '2025-01–2026-07', updatedAt: '2026-07-31', resources: [], licence: 'CC BY 4.0', licenceClass: 'attribution', access: 'api', level: 'l2', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null },
  tables: [{ tableId: 'dt:credit', sheet: 'AR-EN', shape: 'long', nRows: 34, nCols: 3, periodRange: '2026-01–2026-02', unparsedRows: 1, columns: [
    { key: 'date', labelEn: 'Date', labelAr: 'التاريخ', kind: 'period', unit: 'unknown', scale: 0, basePeriod: null, nulls: 0 },
    { key: 'activity', labelEn: 'Economic activity', labelAr: 'النشاط الاقتصادي', kind: 'dimension', unit: 'unknown', scale: 0, basePeriod: null, nulls: 0 },
    { key: 'value', labelEn: 'Credit', labelAr: 'الائتمان', kind: 'numeric', unit: 'SAR', scale: 6, basePeriod: null, nulls: 0 },
  ], previewRows: [['Date', 'Activity', 'Credit'], ['2026-01', 'Total', '2200000'], ['2026-02', 'Total', '2300000']] }],
};
const meta = { title: 'Saudi data/Dataset answer card', component: DatasetAnswerCard, args: { answer } } satisfies Meta<typeof DatasetAnswerCard>;
export default meta; type Story = StoryObj<typeof meta>;
export const Ready: Story = {};
export const Line: Story = {};
export const Bars: Story = { args: { answer: { ...answer, tables: [{ ...answer.tables[0], nRows: 3, unparsedRows: 0, previewRows: [['Date', 'Activity', 'Credit'], ['2026-02', 'Households', '2300000'], ['2026-02', 'Businesses', '1800000'], ['2026-02', 'Government', '900000']] }] } } };
export const TableOnly: Story = { args: { answer: { ...answer, tables: [{ ...answer.tables[0], columns: [...answer.tables[0].columns, { key: 'change', labelEn: 'Change', labelAr: 'التغير', kind: 'numeric', unit: 'percent', scale: 0, basePeriod: null, nulls: 0 }], previewRows: [['Date', 'Activity', 'Credit', 'Change'], ['2026-01', 'Total', '2200000', '2.1'], ['2026-02', 'Total', '2300000', '3.4']] }] } } };
export const Unparsed: Story = { args: { answer: { ...answer, tables: [{ ...answer.tables[0], unparsedRows: 7 }] } } };
export const Imported: Story = { args: { answer: { ...answer, imported: true } } };
export const Stale: Story = { args: { answer: { ...answer, stale: true } } };
export const Restricted: Story = { args: { answer: { ...answer, exportAllowed: false, dataset: { ...answer.dataset, licence: 'CC BY-NC-ND', licenceClass: 'non_commercial' } } } };
export const Arabic: Story = { decorators: [StoryComponent => <div dir="rtl"><StoryComponent /></div>] };
