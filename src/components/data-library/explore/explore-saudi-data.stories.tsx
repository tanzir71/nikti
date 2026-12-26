import type { CatalogueCategorySummary, CatalogueDataset, CatalogueSourceSummary } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { ExploreSaudiData } from './explore-saudi-data';

const sources: CatalogueSourceSummary[] = [
  { id: 'datasaudi', status: 'ready', records: 278, lastAttemptAt: '2026-10-05', lastSuccessAt: '2026-10-05', message: null },
  { id: 'kapsarc', status: 'blocked', records: 447, lastAttemptAt: '2026-10-05', lastSuccessAt: '2026-10-05', message: 'Import-only while API permission is pending.' },
  { id: 'odp', status: 'unreachable', records: 0, lastAttemptAt: '2026-10-05', lastSuccessAt: null, message: 'Not reachable from this network.' },
];
const datasets: CatalogueDataset[] = [{ datasetId: 'datasaudi:cpi', sourceId: 'datasaudi', nativeId: 'cpi', publisherId: 'gastat', publisherNameEn: 'General Authority for Statistics', publisherNameAr: 'الهيئة العامة للإحصاء', titleEn: 'Consumer Price Index by division and city', titleAr: 'الرقم القياسي لأسعار المستهلك حسب القسم والمدينة', descriptionEn: null, descriptionAr: null, categories: ['Prices'], tags: ['الأسعار'], frequency: 'monthly', timeCoverage: null, updatedAt: null, resources: [], licence: null, licenceClass: 'unknown', access: 'api', level: 'l1', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null }];
const categories: CatalogueCategorySummary[] = [{ label: 'Prices', count: 84, mapped: 9, downloaded: 14, available: 55, importOnly: 6 }, { label: 'Justice', count: 618, mapped: 3, downloaded: 21, available: 511, importOnly: 83 }];
const meta = { title: 'Saudi data/Explore', component: ExploreSaudiData, args: { initialSources: sources, initialDatasets: datasets, initialCategories: categories, loadOnMount: false } } satisfies Meta<typeof ExploreSaudiData>;
export default meta; type Story = StoryObj<typeof meta>;
export const Browse: Story = {};
