import { desktop as invoke } from '@/lib/ipc';

export type NetworkSource = {
  id: string;
  name: string;
  license: string;
  hosts: string[];
  enabled: boolean;
  fetched: number | null;
};
export type RequestRow = {
  at: number;
  host: string;
  kind: string;
  tier: string;
  reason: string;
  sent: number;
  received: number;
  status: number | null;
  blocked: string | null;
  durationMs?: number | null;
};
export type Network = {
  sip?: { host: string; enabled: boolean } | null;
  feeds: import('./feeds').Feed[];
  started: boolean;
  offline: boolean;
  private: boolean;
  contact: string | null;
  saudi: boolean;
  sources: NetworkSource[];
  models: string[];
  log: RequestRow[];
  destinations?: Array<
    Pick<RequestRow, 'host' | 'kind' | 'tier' | 'reason'> & { count: number }
  >;
  skills: number;
  withoutModel: number;
};
export type WorkspaceUsage = {
  total: number;
  database: number;
  documents: number;
  calls: number;
  models: number;
  sample: number;
};
export type WorkspaceInfo = {
  scheduled: boolean;
  path: string;
  databaseBytes: number;
  backup: string | null;
  version: string;
};
export type LocalServer = {
  provider: string;
  base: string;
  found: boolean;
  models: { id: string; context: number | null }[];
};
export type Choices = {
  sources: string[];
  offline: boolean;
  contact: string;
  saudi: boolean;
};
export const packs = [
  {
    name: 'Company filings',
    ids: ['sec_edgar'],
    detail: 'SEC EDGAR. No key needed.',
  },
  {
    name: 'Identifiers and sanctions',
    ids: ['gleif', 'ofac', 'un_sanctions'],
    detail: 'GLEIF, OFAC and UN lists.',
  },
  {
    name: 'Rates and macro',
    ids: ['ecb_fx', 'imf', 'worldbank'],
    detail: 'ECB, IMF and World Bank.',
  },
  {
    name: 'Saudi open data pack',
    ids: [
      'datasaudi',
      'nsdp_sdmx',
      'sama_stat',
      'saudi_registers',
      'saudi_documents',
      'cma_open_data',
      'etimad',
    ],
    detail: 'Bundled data works offline.',
  },
  {
    name: 'News volume',
    ids: ['gdelt_doc'],
    detail: 'GDELT. Sends company names.',
  },
];
export const initialChoices: Choices = {
  sources: packs.slice(0, 3).flatMap(p => p.ids),
  offline: false,
  contact: '',
  saudi: false,
};
export const readNetwork = () => invoke<Network>('device_network');
export const workspaceInfo = () => invoke<WorkspaceInfo>('workspace_info');
export const saveNetwork = (choices: Choices) =>
  invoke<void>('configure_network', { choices });
export const chooseFolder = () => invoke<string | null>('workspace_choose');
export const switchFolder = (path: string) =>
  invoke<void>('workspace_switch_on_restart', { path });
export const discover = () => invoke<LocalServer[]>('discover_models');
export const asChoices = (data: Network): Choices => ({
  offline: data.offline,
  contact: data.contact ?? '',
  sources: data.sources.filter(s => s.enabled).map(s => s.id),
  saudi: data.saudi,
});
export function setPack(choices: Choices, index: number, on: boolean) {
  const ids = packs[index].ids;
  const sources = [
    ...choices.sources.filter(id => !ids.includes(id)),
    ...(on ? ids : []),
  ];
  return { ...choices, sources, saudi: index === 3 ? on : choices.saudi };
}
export function size(bytes: number) {
  return bytes < 1024
    ? bytes + ' B'
    : bytes < 1048576
      ? (bytes / 1024).toFixed(1) + ' KB'
      : bytes < 1073741824
        ? (bytes / 1048576).toFixed(1) + ' MB'
        : (bytes / 1073741824).toFixed(1) + ' GB';
}
