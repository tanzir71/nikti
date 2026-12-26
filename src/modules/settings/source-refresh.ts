import type { SourceQuery, SourceSyncResult } from '@contracts/index';
import { refreshPacks, syncCatalogues, syncPublicSource } from '@/lib/ipc';

// A source ID is a registry entry. Some entries refresh a collection or a
// catalogue instead of accepting an entity query.
type RequestMode =
  | 'query'
  | 'list'
  | 'series'
  | 'rates'
  | 'views'
  | 'pack'
  | 'catalogue'
  | 'local';
type RequestInfo = {
  mode: RequestMode;
  sends: string;
  label?: string;
  maxLength?: number;
  help?: string;
};

const series: RequestInfo = {
  mode: 'series',
  sends: 'Country, economic indicator and years',
  label: 'Three-letter country code',
  maxLength: 3,
};
const list: RequestInfo = { mode: 'list', sends: 'Public list request only' };
const sources: Record<string, RequestInfo> = {
  sec_edgar: {
    mode: 'query',
    sends: 'Public company identifier and your SEC contact',
    label: 'Ticker or CIK',
    maxLength: 14,
  },
  gleif: {
    mode: 'query',
    sends: 'Legal entity identifier or company name',
    label: 'LEI or registered company name',
  },
  wikidata: {
    mode: 'query',
    sends: 'Public search terms',
    label: 'Entity name',
    maxLength: 160,
  },
  gdelt_doc: {
    mode: 'query',
    sends: 'Company name as a search term',
    label: 'Company name',
    maxLength: 300,
    help: 'Checks news volume over the last three months.',
  },
  wikimedia_pageviews: {
    mode: 'views',
    sends: 'Article title, language and dates',
    label: 'Wikipedia article title',
    maxLength: 300,
  },
  opensanctions: {
    mode: 'query',
    sends: 'Entity ID and the configured provider key',
    label: 'OpenSanctions entity ID',
    maxLength: 100,
    help: 'Requires a configured licence and provider key.',
  },
  ofac: list,
  un_sanctions: list,
  worldbank: series,
  imf: series,
  ecb_fx: {
    mode: 'rates',
    sends: 'Daily list request or quote currencies and dates',
    label: 'Quote currencies, separated by commas',
    help: 'The euro is the base currency. Choose up to 32 others, such as USD, GBP. Use a range of at most 550 days.',
  },
  etimad: {
    mode: 'list',
    sends: 'Public tender file request',
    help: 'Requires a configured CSV endpoint and a verified column map.',
  },
  nsdp_sdmx: { mode: 'pack', sends: 'Published series and file requests' },
  datasaudi: { mode: 'pack', sends: 'Selected public indicators and periods' },
  saudi_registers: { mode: 'pack', sends: 'Published register requests' },
  saudi_documents: {
    mode: 'pack',
    sends: 'Official publication and document requests',
  },
  cma_open_data: {
    mode: 'catalogue',
    sends: 'Public catalogue request',
    help: 'Refreshes the list of available datasets. Choose individual files in Browse datasets.',
  },
  sama_stat: {
    mode: 'catalogue',
    sends: 'Public statistical listings',
    help: 'Read the 14 registered Saudi Central Bank category pages and their access policy. Individual reports stay on the publisher’s site until you choose one.',
  },
};
export function sourceRequest(id: string): RequestInfo {
  return Object.hasOwn(sources, id)
    ? sources[id]
    : {
        mode: 'local',
        sends: 'No automatic request',
        help: 'Direct refresh is unavailable for this source.',
      };
}

export function sourceQuery(id: string, fields: FormData): SourceQuery {
  const { mode } = sourceRequest(id);
  const field = (name: string) => String(fields.get(name) ?? '').trim();
  const query: SourceQuery = {
    entity: null,
    forceRefresh: true,
    offline: false,
  };
  if (mode === 'local')
    throw new Error('Direct refresh is unavailable for this source.');
  if (
    mode === 'pack' ||
    mode === 'catalogue' ||
    mode === 'list' ||
    (mode === 'rates' && field('history') !== 'on')
  )
    return query;
  const term = field('entity');
  if (!term) throw new Error('Enter a value before fetching.');
  query.entity =
    id === 'sec_edgar'
      ? term.toUpperCase()
      : id === 'gleif' && /^lei:/i.test(term)
        ? 'LEI:' + term.slice(4).toUpperCase()
        : term;
  if (mode === 'query') return query;
  const start = field('start');
  const end = field('end');
  if (!start || !end || start > end)
    throw new Error('Choose a start and end in chronological order.');
  query.startDate = start;
  query.endDate = end;
  if (mode === 'series') {
    if (!/^[A-Za-z]{3}$/.test(term))
      throw new Error('Use a three-letter country code.');
    if (
      !/^\d{4}$/.test(start) ||
      !/^\d{4}$/.test(end) ||
      Number(end) - Number(start) > 50
    )
      throw new Error('Enter four-digit years no more than 50 years apart.');
    query.entity = term.toUpperCase() + ':' + field('metric');
  } else if (mode === 'views') {
    query.entity = field('language') + ':' + term;
  } else {
    query.entity = term.toUpperCase();
  }
  return query;
}

export function describeRefresh(result: SourceSyncResult): string {
  if (result.check.verdict !== 'confirmed') {
    const reason =
      result.check.notCheckedReason ||
      'The source did not confirm the refresh.';
    throw new Error(result.cacheHit ? 'Used cached data. ' + reason : reason);
  }
  if (result.cacheHit) return 'Used the saved response.';
  if (
    result.sourceId === 'gdelt_doc' ||
    result.sourceId === 'wikimedia_pageviews'
  )
    return 'Updated the public activity data.';
  return (
    'Refresh complete. ' +
    result.claimCount +
    (result.claimCount === 1 ? ' claim returned.' : ' claims returned.')
  );
}

export async function refreshSource(
  id: string,
  fields: FormData,
  requestId: string,
): Promise<string> {
  const query = sourceQuery(id, fields);
  const { mode } = sourceRequest(id);
  if (mode === 'pack') {
    const { outcomes } = await refreshPacks(id, requestId);
    const result = outcomes.find(o => o.sourceId === id);
    if (!result) throw new Error('This source returned no update status.');
    if (result.status !== 'ready' || result.failures.length) {
      throw new Error(
        [
          result.status === 'ready'
            ? 'Some files could not be refreshed.'
            : 'Update ' + result.status + '.',
          ...result.failures.slice(0, 3),
        ].join(' '),
      );
    }
    return (
      'Updated the collection. Added ' +
      result.observationsAdded +
      (result.observationsAdded === 1 ? ' observation.' : ' observations.')
    );
  }
  if (mode === 'catalogue') {
    const catalogue = id === 'cma_open_data' ? 'cma_odl' : id;
    const result = (await syncCatalogues(catalogue, requestId)).find(
      o => o.sourceId === catalogue,
    );
    if (result?.status !== 'ready')
      throw new Error(result?.message || 'The catalogue could not be updated.');
    return (
      'Updated the catalogue. ' +
      result.records +
      (result.records === 1 ? ' dataset.' : ' datasets.')
    );
  }
  return describeRefresh(await syncPublicSource(id, query, requestId));
}
