// Frame 09, local fictional comparison and edge decisions only.
import { useState } from 'react';
import { Graph, type View } from '@/modules/graph/graph';
import { Dialog } from '@/ui';
import type { ModelEdgeReview } from '@contracts/index';
import { setTauriMockHandlers } from '../../../.storybook/tauri-mock';

function sample(): View {
  const entities = [
    ['Kestrel Payments Inc.', 'KSTL · LEI 5493…M2J8'],
    ['Aldergate Holdings plc', 'LEI 2138…7K41'],
    ['Founders trust', 'Filing'],
    ['Public float', 'Filing'],
    ['Kestrel Payments Europe B.V.', 'LEI 7245…Q0X2'],
    ['Kestrel Remit FZE', 'Exhibit 21'],
    ['Paylane Software Ltd', 'LEI 2138…9D30'],
    ['Kestrel Processing', 'Exhibit 21'],
    ['Corvane Semiconductor', 'CRVN'],
    ['Vesta Insurance', 'VSTA'],
    ['Morrow Capital Partners', ''],
  ].map(([name, identifier], i) => ({
    id: String(i),
    name,
    identifier,
    held: [0, 8, 9].includes(i),
    kind: 'company',
  }));
  const specs: [number, number, string, string | null, string, boolean?][] = [
    [1, 0, 'owns', '62', 'GLEIF'],
    [2, 0, 'owns', '21', 'DEF 14A'],
    [3, 0, 'owns', '17', '10-K'],
    [0, 4, 'owns', '100', 'GLEIF'],
    [0, 5, 'owns', '100', 'Name match'],
    [0, 6, 'owns', '51', 'GLEIF'],
    [0, 7, 'owns', null, 'Filing'],
    [0, 8, 'common_director', null, 'Proxy statement'],
    [0, 9, 'common_director', null, 'Proxy statement'],
    [0, 10, 'common_director', null, 'Proxy statement', true],
    [6, 0, 'supplies', null, 'Note 16', true],
    [1, 0, 'guarantees', null, '8-K exhibit', true],
  ];
  return {
    center: '0',
    entities,
    documents: [],
    edges: specs.map(([src, dst, kind, value, source, model = false], i) => ({
      id: 'edge/' + i,
      src: String(src),
      dst: String(dst),
      kind,
      value,
      unit: value ? '%' : null,
      model,
      detail:
        i === 4
          ? 'Exhibit 21 lists Kestrel Remit FZE as a wholly owned subsidiary.'
          : source,
      document: 'source/' + i,
      page: 1,
      source,
    })),
    matches: [
      {
        source: 'ofac',
        entityId: '5',
        recordId: 'example',
        fingerprint: 'comparison',
        decision: null,
        company: {
          name: entities[5].name,
          country: 'UAE',
          registered: '2019',
          identifier: 'Exhibit 21 only',
        },
        entry: {
          name: 'Kestrel Remittance',
          country: 'UAE',
          registered: '2011',
          identifier: 'Licence no. on list',
        },
      },
    ],
  };
}

export function graphMocks() {
  const data = sample();
  const list = (): ModelEdgeReview[] =>
    data.edges
      .filter(e => e.model)
      .map(e => ({
        reviewKey: e.id,
        edgeId: Number(e.id.slice(5)),
        sourceId: e.src,
        targetId: e.dst,
        sourceName: data.entities[Number(e.src)].name,
        targetName: data.entities[Number(e.dst)].name,
        kind: e.kind,
        period: null,
        value: null,
        unit: null,
        confidence: 0.8,
        verbatim: 'Read from ' + e.source,
        citation: {
          documentId: e.document,
          backendRecordId: e.id,
          page: e.page,
          bbox: { x1: 0, x2: 0, y1: 1, y2: 1 },
          recordAsOf: '2026-12-24T02:14:00Z',
        },
      }));
  setTauriMockHandlers({
    graph_lanes: args => {
      const center = (args as { entityId?: string }).entityId || '0';
      return {
        ...data,
        center,
        edges: data.edges.filter(e => e.src === center || e.dst === center),
        matches: ['0', '5'].includes(center) ? data.matches : [],
      };
    },
    list_model_edge_reviews: list,
    review_model_edge: args => {
      const { reviewKey, outcome } = args as {
        reviewKey: string;
        outcome: string;
      };
      data.edges = data.edges.flatMap(e =>
        e.id !== reviewKey
          ? [e]
          : outcome === 'confirmed'
            ? [{ ...e, model: false }]
            : [],
      );
    },
    sanction_match_review: args => {
      const { entityId, same } = args as { entityId: string; same: boolean };
      data.matches = data.matches.map(m =>
        m.entityId === entityId ? { ...m, decision: same } : m,
      );
    },
  });
  return () => setTauriMockHandlers({});
}
export function GraphFixture() {
  const [detail, show] = useState('');
  return (
    <>
      <Graph
        id="0"
        notices={0}
        onActivity={() => {}}
        onRefresh={() => {}}
        openCompany={() => show('The company record is fictional.')}
        onPlan={async () => {
          throw new Error('Call plans are disabled in this example.');
        }}
      />
      {detail && (
        <Dialog title="Company" onClose={() => show('')}>
          <p>{detail}</p>
        </Dialog>
      )}
    </>
  );
}
