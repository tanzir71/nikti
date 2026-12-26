import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CatalogueDataset, DatasetAnswer, PackStatus } from '@contracts/index';
import { ExploreSaudiData } from './explore-saudi-data';
import { DataLibraryRow } from '@/components/sources/data-library-row';
import { SourcesView } from '@/views/sources-view';
import * as ipc from '@/lib/ipc';

vi.mock('@/lib/ipc', () => ({
  getCataloguePage: vi.fn(), getCatalogueSources: vi.fn(async () => []), getSourceRegister: vi.fn(async () => []), getHostReachability: vi.fn(async () => []),
  getDatasetAnswer: vi.fn(), getDatasetRows: vi.fn(), fetchDataset: vi.fn(), importDatasetFile: vi.fn(), syncCatalogues: vi.fn(), refreshPacks: vi.fn(),
  getPackStatus: vi.fn(async () => []), getPublicOffline: vi.fn(async () => false), listPublicEgress: vi.fn(async () => []), listPublicSources: vi.fn(async () => []),
  listenPackUpdates: vi.fn(async () => () => {}), setPublicOffline: vi.fn(), setPublicSourceEnabled: vi.fn(),
  browseSourceAssets: vi.fn(async () => []),
  getGovernmentCoverage: vi.fn(async () => ({ publishers: [], directoryComplete: false, expectedEntities: 363, directoryMessage: 'Directory unavailable' })),
  controlGovernmentDiscovery: vi.fn(), getPublicationsPage: vi.fn(), getSourceItemsPage: vi.fn(), getPublicationPreview: vi.fn(), getPublicationDocument: vi.fn(), importPublicationFile: vi.fn(), fetchPublication: vi.fn(), exportPublication: vi.fn(),
}));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => 'fixture.xlsx'), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@/lib/pdf', () => ({ extractPdfText: vi.fn() }));

const dataset: CatalogueDataset = { datasetId: 'datasaudi:gastat_inflation', sourceId: 'datasaudi', nativeId: 'gastat_inflation', publisherId: 'gastat', publisherNameEn: 'GASTAT', publisherNameAr: null, titleEn: 'Consumer Price Index', titleAr: null, descriptionEn: 'Download contains up to 1000 rows, a subset of the official dataset.', descriptionAr: null, categories: ['Prices'], tags: [], frequency: 'monthly', timeCoverage: '2020-01–2026-07', updatedAt: null, resources: [{ id: 'data', name: 'Data', format: 'json', url: 'https://api.datasaudi.sa/data', size: null, tabular: true }, { id: 'page', name: 'Publisher', format: 'page', url: 'https://datasaudi.sa/en', size: null, tabular: false }], licence: null, licenceClass: 'unknown', access: 'api', level: 'l3', firstSeenAt: '2026-10-05', lastSeenAt: '2026-10-05', removedAt: null };
const answer: DatasetAnswer = { dataset, publisherChain: 'GASTAT via DataSaudi', stale: true, imported: false, exportAllowed: false, alsoPublishedBy: [], tables: ['sheet-one', 'sheet-two'].map((tableId, index) => ({ tableId, sheet: index ? 'Jeddah' : 'Riyadh', shape: 'long', nRows: 75, nCols: 2, periodRange: '2020-01–2026-07', unparsedRows: 0, previewRows: [], columns: [{ key: 'period', labelEn: 'Period', labelAr: null, kind: 'period', unit: '', scale: 0, basePeriod: null, nulls: 0 }, { key: 'value', labelEn: 'Index', labelAr: null, kind: 'numeric', unit: 'index', scale: 0, basePeriod: '2018=100', nulls: 0 }] })) };
const pack: PackStatus = { id: 'datasaudi', titleEn: 'DataSaudi', titleAr: '', tier: 'B', status: 'unreachable', lastAttemptAt: null, lastSuccessAt: null, publisherAsOf: null, message: null, seriesCount: 0, observationCount: 0 };

beforeEach(() => {
  vi.mocked(ipc.getSourceItemsPage).mockResolvedValue({items: [], total: 0, offset: 0, publishers: [], topics: [], downloadableDatasetCount: 0});
  vi.mocked(ipc.getCataloguePage).mockResolvedValue({ datasets: [dataset], total: 1, localDatasetIds: [dataset.datasetId], publishers: [{ id: 'gastat', label: 'GASTAT' }], categories: [{ label: 'prices', count: 1, mapped: 1, downloaded: 1, available: 0, importOnly: 0 }] });
  vi.mocked(ipc.getDatasetAnswer).mockResolvedValue(answer);
  vi.mocked(ipc.getDatasetRows).mockImplementation(async (_id, _table, offset = 0) => ({ rows: [[offset ? '2020-02' : '2026-07', offset ? '99.0100' : '12345678901234567890.0123']], total: 75, offset, origins: [{ snapshotSha256: 'snapshot', locator: 'row:1' }] }));
});

describe('Sources browser', () => {
  it('separates a failed publication check from local availability and browser restrictions', async () => {
    vi.mocked(ipc.getSourceItemsPage).mockResolvedValue({items:[{kind:'publication',publication:{id:'gov:moh:timeout',publisherId:'moh',publisher:'Ministry of Health',title:'Recorded timeout',language:'en',kind:'publication',url:'https://www.moh.gov.sa/report.pdf',publisherUrl:null,format:'pdf',topics:['health'],period:null,versionDate:null,documentId:null,error:'Request timed out',local:false}}],total:1,offset:0,publishers:[],topics:[],downloadableDatasetCount:0});
    render(<ExploreSaudiData />);
    fireEvent.change(screen.getByLabelText('Content type'),{target:{value:'publications'}});
    await screen.findByText('Recorded timeout');
    expect(screen.getByText('Not downloaded · Last check failed')).toBeInTheDocument();
    expect(screen.queryByText('Browser download required')).not.toBeInTheDocument();
  });
  it('shares filters and filtered pagination for registers across local and discovery views', async () => {
    vi.mocked(ipc.getSourceItemsPage).mockResolvedValue({items: [{kind: 'register',asset: {id:'sama_licensed_banks:recorded',kind:'register',title:'Recorded bank',issuer:'sama_licensed_banks',preview:['Exact 1.2300'],officialUrl:'https://www.sama.gov.sa/recorded',updatedAt:null},publisherId:'sama',publisher:'Saudi Central Bank',topics:['bank']}],total:60,offset:0,publishers:[{id:'sama',label:'Saudi Central Bank'}],topics:['bank'],downloadableDatasetCount:0});
    render(<ExploreSaudiData offline />);
    fireEvent.change(screen.getByLabelText('Content type'), {target: {value:'registers'}});
    await screen.findByText('Recorded bank');
    expect(ipc.getSourceItemsPage).toHaveBeenLastCalledWith(expect.objectContaining({contentType:'registers',localOnly:true,offset:0}));
    fireEvent.change(screen.getByLabelText('Publisher'), {target:{value:'sama'}});
    fireEvent.change(screen.getByLabelText('Topic'), {target:{value:'bank'}});
    fireEvent.change(screen.getByLabelText('Search sources'), {target:{value:'bank licences'}});
    fireEvent.click(screen.getByRole('button',{name:'Search'}));
    await waitFor(() => expect(ipc.getSourceItemsPage).toHaveBeenLastCalledWith(expect.objectContaining({query:'bank licences',publisher:'sama',topic:'bank',offset:0})));
    fireEvent.click(screen.getByRole('button',{name:'Next'}));
    await waitFor(() => expect(ipc.getSourceItemsPage).toHaveBeenLastCalledWith(expect.objectContaining({offset:50,publisher:'sama',topic:'bank'})));
    fireEvent.click(screen.getByRole('tab',{name:'Find more'}));
    await waitFor(() => expect(ipc.getSourceItemsPage).toHaveBeenLastCalledWith(expect.objectContaining({contentType:'registers',localOnly:false,offset:0,query:'bank licences'})));
  });

  it('previews datasets in mixed typed results without fetching and retains the exact selection', async () => {
    const use=vi.fn();
    vi.mocked(ipc.getSourceItemsPage).mockResolvedValue({items:[{kind:'dataset',dataset,local:true}],total:1,offset:0,publishers:[],topics:[],downloadableDatasetCount:1});
    render(<ExploreSaudiData offline onUseSource={use} />);
    fireEvent.change(screen.getByLabelText('Content type'),{target:{value:'all'}});
    fireEvent.click(await screen.findByRole('button',{name:'Preview'}));
    await screen.findByText('12345678901234567890.0123');
    fireEvent.click(screen.getByRole('button',{name:'Use in a question'}));
    expect(use).toHaveBeenCalledWith({kind:'dataset',dataset});
    expect(ipc.fetchDataset).not.toHaveBeenCalled();
  });
  it('opens stored data without a download and hands off its exact ID without submitting', async () => {
    const use = vi.fn(); render(<ExploreSaudiData offline onUseDataset={use} />);
    expect(screen.getByRole('tab', { name: 'On this device' })).toHaveAttribute('aria-selected', 'true');
    await screen.findByRole('button', { name: 'Consumer Price Index' });
    expect(ipc.getCataloguePage).toHaveBeenCalledWith(expect.objectContaining({ localOnly: true }));
    fireEvent.click(screen.getByRole('button', { name: 'Preview' }));
    await screen.findByText('12345678901234567890.0123');
    expect(ipc.fetchDataset).not.toHaveBeenCalled();
    expect(screen.getByText(/stored copy remains usable/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Use in a question' }));
    expect(use).toHaveBeenCalledWith(expect.objectContaining({ datasetId: dataset.datasetId }));
    expect(screen.getByRole('button', { name: 'Check for update' })).toBeDisabled();
  });

  it('passes search and filters together before pagination', async () => {
    render(<ExploreSaudiData />); await screen.findByRole('button', { name: 'Consumer Price Index' });
    fireEvent.change(screen.getByLabelText('Publisher'), { target: { value: 'gastat' } });
    fireEvent.change(screen.getByLabelText('Topic'), { target: { value: 'prices' } });
    fireEvent.change(screen.getByLabelText('Search sources'), { target: { value: 'CPI Riyadh' } });
    fireEvent.click(screen.getByRole('button', { name: 'Search' }));
    await waitFor(() => expect(ipc.getCataloguePage).toHaveBeenLastCalledWith(expect.objectContaining({ query: 'CPI Riyadh', publisher: 'gastat', category: 'prices', localOnly: true, offset: 0 })));
    expect(screen.queryByText('CATALOGUED')).not.toBeInTheDocument();
  });

  it('paginates exact raw values and switches sheets with the offset reset', async () => {
    render(<ExploreSaudiData />); fireEvent.click(await screen.findByRole('button', { name: 'Preview' }));
    await screen.findByText('12345678901234567890.0123');
    fireEvent.click(screen.getByRole('button', { name: 'Next rows' }));
    await screen.findByText('99.0100');
    expect(ipc.getDatasetRows).toHaveBeenLastCalledWith(dataset.datasetId, 'sheet-one', 50, 50);
    fireEvent.change(screen.getByLabelText('Sheet or series'), { target: { value: 'sheet-two' } });
    await waitFor(() => expect(ipc.getDatasetRows).toHaveBeenLastCalledWith(dataset.datasetId, 'sheet-two', 0, 50));
  });

  it('disables new downloads offline but leaves local browsing available', async () => {
    vi.mocked(ipc.getCataloguePage).mockResolvedValue({ datasets: [{ ...dataset, level: 'l1' }], total: 1, localDatasetIds: [], publishers: [], categories: [] });
    render(<ExploreSaudiData offline />); fireEvent.click(screen.getByRole('tab', { name: 'Find more' }));
    expect(await screen.findByRole('button', { name: 'Download and preview' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Consumer Price Index' })).not.toBeDisabled();
  });

  it('refreshes the list and preview after imports', async () => {
    vi.mocked(ipc.importDatasetFile).mockResolvedValue({ state: 'ready', tableIds: answer.tables.map(table => table.tableId), series: [] });
    render(<ExploreSaudiData />); fireEvent.click(await screen.findByRole('button', { name: 'Preview' }));
    await screen.findByText('12345678901234567890.0123');
    const reads = vi.mocked(ipc.getCataloguePage).mock.calls.length;
    fireEvent.click(screen.getByRole('button', { name: 'Import downloaded file' }));
    await waitFor(() => expect(ipc.importDatasetFile).toHaveBeenCalledWith(dataset.datasetId, 'fixture.xlsx'));
    await waitFor(() => expect(vi.mocked(ipc.getCataloguePage).mock.calls.length).toBeGreaterThan(reads));
  });

  it('shows blocked-download fallback and retains stored data', async () => {
    vi.mocked(ipc.fetchDataset).mockResolvedValue({ state: 'blocked', reason: 'waf_403', importHint: { officialUrl: 'https://datasaudi.sa/en', acceptedFormats: ['json'], message: 'Open the official page and import the file.' } });
    render(<ExploreSaudiData />); fireEvent.click(await screen.findByRole('button', { name: 'Preview' }));
    await screen.findByText('12345678901234567890.0123');
    fireEvent.click(screen.getByRole('button', { name: 'Check for update' }));
    await screen.findByText('Download needs attention');
    expect(screen.getByRole('button', { name: 'Open official page' })).toBeInTheDocument();
    expect(screen.getByText('12345678901234567890.0123')).toBeInTheDocument();
  });

  it('keeps switches and request logs in Source settings', async () => {
    render(<SourcesView onClose={() => {}} />); await screen.findByRole('button', { name: 'Consumer Price Index' });
    expect(screen.queryByText('Offline mode')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Source settings' }));
    expect(screen.getByText('Offline mode')).toBeInTheDocument();
    expect(screen.getByText('Connector switches')).toBeInTheDocument();
    expect(screen.getByText('Request log')).toBeInTheDocument();
  });
});

describe('Availability and last attempt', () => {
  it('never claims an older copy or a failed check for an untouched empty pack', () => {
    render(<DataLibraryRow pack={pack} />);
    expect(screen.getByText('Not checked')).toBeInTheDocument();
    expect(screen.queryByText(/stored copy remains|last check failed|last good/i)).not.toBeInTheDocument();
  });
  it('uses the attempt timestamp and separates refresh failure from the cached copy', () => {
    render(<DataLibraryRow pack={{ ...pack, lastAttemptAt: 200, lastSuccessAt: 100, observationCount: 10, publisherAsOf: '2026-07' }} />);
    expect(screen.getByText('On this device')).toBeInTheDocument();
    expect(screen.getByText(/last check failed.*stored copy remains/i)).toBeInTheDocument();
    expect(screen.getByText(new Date(200 * 1000).toLocaleString())).toBeInTheDocument();
    expect(screen.queryByText(new Date(100 * 1000).toLocaleString())).not.toBeInTheDocument();
  });
});
