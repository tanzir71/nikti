import type { CatalogueDataset } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { CatalogueRow } from './catalogue-row';

const base: CatalogueDataset = { datasetId: 'datasaudi:cpi', sourceId: 'datasaudi', nativeId: 'cpi', publisherId: 'gastat', publisherNameEn: 'General Authority for Statistics', publisherNameAr: 'الهيئة العامة للإحصاء', titleEn: 'Consumer Price Index by division and city', titleAr: 'الرقم القياسي لأسعار المستهلك حسب القسم والمدينة', descriptionEn: null, descriptionAr: null, categories: ['Prices'], tags: [], frequency: 'monthly', timeCoverage: '2020–2026', updatedAt: '2026-09-30', resources: [], licence: 'Open data licence', licenceClass: 'open', access: 'api', level: 'l1', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null };
const meta = { title: 'Saudi data/Catalogue row', component: CatalogueRow, args: { dataset: base } } satisfies Meta<typeof CatalogueRow>;
export default meta; type Story = StoryObj<typeof meta>;
export const AvailableApi: Story = {};
export const RegisteredFile: Story = { args: { dataset: { ...base, level: 'l0', access: 'file' } } };
export const DownloadedPage: Story = { args: { dataset: { ...base, level: 'l2', access: 'page' } } };
export const MappedImportOnly: Story = { args: { dataset: { ...base, level: 'l3', access: 'import_only' }, hostState: 'geo_fenced' } };
export const Paid: Story = { args: { dataset: { ...base, access: 'paid', licenceClass: 'restricted' } } };
