import type { FetchStatus } from '@contracts/index';

export function SourceBadge({ source, status }: { source: string; status?: FetchStatus }) {
  return <span className={`source-badge ${status ?? 'idle'}`}><i aria-hidden="true" />{sourceLabel(source)}</span>;
}

export function sourceLabel(source: string) {
  const labels: Record<string, string> = {
    local: 'Local evidence', sec_edgar: 'SEC EDGAR',
    worldbank: 'World Bank', imf: 'IMF', gleif: 'GLEIF', wikidata: 'Wikidata',
    ecb_fx: 'ECB', ofac: 'OFAC', un_sanctions: 'UN sanctions',
  };
  return labels[source] ?? source.replaceAll('_', ' ');
}
