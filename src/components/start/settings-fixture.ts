// Fictional device details for frame 10. All changes are in-memory and reset
// when the story closes. The fixture has no installed voice engine.
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';
import type { Choices, Network, RequestRow } from '@/modules/settings/data';

function today(hour: number, minute: number, second: number) {
  return new Date().setHours(hour, minute, second, 0) / 1000;
}

const providers = [
  ['sec_edgar', 'Filings and XBRL facts', 'data.sec.gov'],
  ['gleif', 'Legal entity records', 'api.gleif.org'],
  ['ecb_fx', 'Reference exchange rates', 'ecb.europa.eu'],
  ['imf', 'IMF', 'imf.org'],
  ['worldbank', 'World Bank', 'worldbank.org'],
  ['ofac', 'OFAC', 'treasury.gov'],
  ['un_sanctions', 'United Nations', 'un.org'],
  ['gdelt_doc', 'News volume', 'api.gdeltproject.org'],
];
function event(
  at: number,
  host: string,
  reason: string,
  sent: number,
  received: number,
  extra: Partial<RequestRow> = {},
): RequestRow {
  return {
    at,
    host,
    reason,
    sent,
    received,
    status: 200,
    tier: 'public',
    kind: 'public_data',
    blocked: null,
    ...extra,
  };
}

export function deviceMocks() {
  const network: Network = {
    started: true,
    offline: false,
    private: true,
    saudi: false,
    contact: 'contact@example.org',
    sources: providers.map(([id, name, host]) => ({
      id,
      name,
      hosts: [host],
      license: 'Example only',
      enabled: id !== 'gdelt_doc',
      fetched: null,
    })),
    feeds: [],
    models: [],
    skills: 60,
    withoutModel: 25,
    log: [
      event(today(9, 52, 44), '127.0.0.1', 'Model call', 6349, 1126, {
        kind: 'model',
        tier: 'loopback',
      }),
      event(today(9, 41, 18), 'fonts.example.org', 'Blocked request', 0, 0, {
        status: null,
        blocked: 'Not on the list',
      }),
      event(
        today(2, 15, 2),
        'ecb.europa.eu',
        'Daily reference rates',
        208,
        4300,
      ),
      event(
        today(2, 14, 30),
        'treasury.gov',
        'Sanctions list refresh',
        208,
        9646900,
      ),
      event(
        today(2, 14, 21),
        'api.gleif.org',
        'Sweep · KSTL child entities',
        300,
        62464,
      ),
      event(
        today(2, 14, 9),
        'data.sec.gov',
        'Sweep · CRVN company facts',
        410,
        356352,
      ),
      event(
        today(2, 14, 7),
        'data.sec.gov',
        'Sweep · HFS company facts',
        410,
        421888,
      ),
    ],
  };
  setTauriMockHandlers({
    device_network: () => network,
    configure_network: args => {
      const { choices } = args as { choices: Choices };
      network.offline = choices.offline;
      network.sources = network.sources.map(s => ({
        ...s,
        enabled: choices.sources.includes(s.id),
      }));
    },
    workspace_info: () => ({
      path: 'D:\\Research\\nikti-workspace',
      backup: String(today(2, 30, 0)),
      scheduled: false,
      databaseBytes: 176000000,
      version: 'Example',
    }),
    workspace_usage: () => ({
      database: 176000000,
      documents: 1670000000,
      calls: 409000000,
      models: 0,
      sample: 0,
      total: 2255000000,
    }),
    inference_configuration: () => ({
      managed: false,
      mode: 'local',
      model: 'qwen3.5-9b',
      providerLabel: 'LM Studio',
      baseUrl: 'http://127.0.0.1:1234/v1',
    }),
    voice_status: () => ({ engine: false, ready: false }),
  });
  return () => setTauriMockHandlers({});
}
