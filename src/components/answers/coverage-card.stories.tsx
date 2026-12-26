import type { CoverageCard as CoverageCardModel } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { CoverageCard } from './coverage-card';

const card: CoverageCardModel = {
  topic: 'mortgages', datasetCount: 12, publisherCount: 4, unreachableHosts: [{
    host: 'open.data.gov.sa', state: 'geo_fenced', evidence: 'tcp timeout ×2',
    firstSeenAt: '2026-10-05', lastCheckedAt: '2026-10-05', networkHint: 'outside KSA?', consecutiveTimeouts: 2,
  }], groups: [{ label: 'Justice', count: 8, more: 5, datasets: [{
    score: 4.2, publisherChain: 'Ministry of Justice via National Open Data Platform', hostState: 'geo_fenced',
    dataset: { datasetId: 'odp:mortgage', sourceId: 'odp', nativeId: 'mortgage', publisherId: 'moj', publisherNameEn: 'Ministry of Justice', publisherNameAr: 'وزارة العدل', titleEn: 'Mortgage deed transactions', titleAr: 'معاملات صكوك الرهن العقاري', descriptionEn: null, descriptionAr: null, categories: ['Justice'], tags: ['mortgage'], frequency: 'quarterly', timeCoverage: '2020–2026', updatedAt: '2026-07-01', resources: [], licence: null, licenceClass: 'unknown', access: 'import_only', level: 'l1', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null },
  }, {
    score: 3.9, publisherChain: 'SAMA via KAPSARC', hostState: 'reachable',
    dataset: { datasetId: 'kapsarc:credit', sourceId: 'kapsarc', nativeId: 'credit', publisherId: 'sama', publisherNameEn: 'SAMA', publisherNameAr: 'البنك المركزي السعودي', titleEn: 'Bank credit by economic activity', titleAr: null, descriptionEn: null, descriptionAr: null, categories: ['Finance'], tags: ['credit'], frequency: 'monthly', timeCoverage: '2010–2026', updatedAt: '2026-07-31', resources: [], licence: 'CC BY', licenceClass: 'attribution', access: 'api', level: 'l2', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null },
  }] }],
};
const meta = { title: 'Saudi data/Coverage answer card', component: CoverageCard, args: { card } } satisfies Meta<typeof CoverageCard>;
export default meta; type Story = StoryObj<typeof meta>;
export const Ready: Story = {};
export const Arabic: Story = { args: { card: { ...card, topic: 'الرهن العقاري' } }, decorators: [StoryComponent => <div dir="rtl"><StoryComponent /></div>] };
export const Offline: Story = { args: { card: { ...card, unreachableHosts: [{ ...card.unreachableHosts[0], state: 'dns_fail', evidence: 'offline' }] } } };
