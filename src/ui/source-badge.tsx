import type { FetchReceipt, FetchStatus } from '@contracts/index';

export function SourceBadge({
  source,
  status,
}: {
  source: string;
  status?: FetchStatus;
}) {
  return (
    <span className={`source-badge ${status ?? 'idle'}`}>
      <i aria-hidden="true" />
      {sourceLabel(source)}
    </span>
  );
}

export function sourceLabel(source: string) {
  const labels: Record<string, string> = {
    local: 'Local evidence',
    sec_edgar: 'SEC EDGAR',
    worldbank: 'World Bank',
    imf: 'IMF',
    gleif: 'GLEIF',
    wikidata: 'Wikidata',
    ecb_fx: 'ECB',
    ofac: 'OFAC',
    un_sanctions: 'UN sanctions',
    local_pdf: 'Local document',
    analyst: 'Analyst entry',
    nsdp_sdmx: 'Saudi NSDP',
    datasaudi: 'DataSaudi',
    cma_open_data: 'CMA open data',
    saudi_registers: 'Saudi registers',
    saudi_documents: 'Saudi documents',
    sama_stat: 'SAMA tables',
    etimad: 'Etimad',
    gdelt_doc: 'GDELT DOC',
    wikimedia_pageviews: 'Wikimedia Pageviews',
    opensanctions: 'OpenSanctions',
  };
  return Object.hasOwn(labels, source)
    ? labels[source]
    : source.replaceAll('_', ' ');
}

export function sourceMessage(receipt: FetchReceipt) {
  if (receipt.status === 'skipped') {
    if (receipt.message === 'disabled')
      return sourceLabel(receipt.source) + ' was turned off for this request.';
    if (receipt.message === 'offline')
      return 'External access was disabled for this request.';
  }
  return receipt.message;
}
