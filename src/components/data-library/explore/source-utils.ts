
import type { CatalogueDataset, HostReachability, HostState, Publication, SourceRegisterEntry } from '@contracts/index';

export function officialUrl(dataset: CatalogueDataset) {
  return dataset.resources.find(resource => resource.format === 'page')?.url ?? dataset.resources[0]?.url;
}
export function datasetHostState(dataset: CatalogueDataset, entries: SourceRegisterEntry[], states: HostReachability[]): HostState {
  const normal = (value: string) => value.toLowerCase().replace(/^www\./, '');
  // Date-only checks are the bundled publisher audit, not an attempt here.
  const checked = states.filter(item => item.lastCheckedAt.length > 10);
  for (const resource of dataset.resources) {
    try {
      const host = normal(new URL(resource.url).hostname);
      const state = checked.find(item => normal(item.host) === host);
      if (state) return state.state;
    } catch { /* A local resource has no remote host. */ }
  }
  const aliases: Record<string, string> = { cma_odl: 'cma', gastat_pubs: 'gastat' };
  const entry = entries.find(item => item.id === (aliases[dataset.sourceId] ?? dataset.sourceId));
  // Shipped observations describe a past network, not the current device.
  return entry && checked.find(item => entry.hosts.some(host => normal(host) === normal(item.host)))?.state || 'unknown';
}
export function browserDownloadRequired(dataset: CatalogueDataset, state?: HostState) {
  return (dataset.access === 'import_only' && dataset.sourceId !== 'cma_odl') ||
    Boolean(state && !['reachable', 'unknown'].includes(state));
}
export function downloadable(dataset: CatalogueDataset) {
  return dataset.sourceId === 'cma_odl' || dataset.resources.some(resource => resource.tabular || resource.format.toLowerCase() === 'pdf');
}
export function publicationBrowserRequired(publication: Pick<Publication, 'id' | 'format' | 'error'>) {
  return publication.id === 'register:cma_registered_accounting_firms' || !['pdf', 'docx', 'html'].includes(publication.format) || /robots|challenge|browser download|http 403|access denied/i.test(publication.error ?? '');
}
export function sourceLabel(id: string) {
  const labels: Record<string, string> = { datasaudi: 'DataSaudi', kapsarc: 'KAPSARC', gastat_pubs: 'GASTAT', odp: 'National Open Data Platform', cma_odl: 'CMA', nsdp: 'Saudi statistics (NSDP)', worldbank: 'World Bank', imf: 'IMF', ilo: 'ILO', comtrade: 'UN Comtrade', jodi: 'JODI', unctad: 'UNCTAD' };
  return labels[id] ?? id;
}
export function errorMessage(value: unknown) { return value instanceof Error ? value.message : String(value); }
export function topicLabel(value: string) { return value.replaceAll('_', ' ').replace(/\b[a-z]/g, letter => letter.toUpperCase()); }
