import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { Check, Phone, Plus, TriangleAlert, X } from 'lucide-react';
import type { ModelEdgeReview } from '@contracts/index';
import {
  Button,
  Dialog,
  EmptyState,
  IconButton,
  SegmentedControl,
  Tag,
  VerdictChip,
} from '@/ui';
import { TopBar } from '@/app/top-bar';
import { listModelEdgeReviews, reviewModelEdge } from '@/lib/ipc';
import { EvidencePdfPreview } from '@/components/evidence/evidence-pdf-preview';

type Entity = {
  id: string;
  name: string;
  identifier: string | null;
  held: boolean;
  kind: string;
};
type Edge = {
  id: string;
  src: string;
  dst: string;
  kind: string;
  value: string | null;
  unit: string | null;
  model: boolean;
  detail: string | null;
  document: string;
  page: number;
  source: string;
};
type Match = {
  source: string;
  entityId: string;
  recordId: string;
  fingerprint: string;
  decision: boolean | null;
  company: Record<string, string | null>;
  entry: Record<string, string | null>;
};
export type View = {
  center: string;
  entities: Entity[];
  edges: Edge[];
  matches: Match[];
  listTimes?: Record<string, number>;
  staleLists?: string[];
  documents: { id: string; name: string; pages: number | null }[];
};
type Props = {
  id: string | null;
  notices: number;
  onActivity: () => void;
  onPlan: (q: string) => Promise<void>;
  openCompany: (id: string) => void;
  onRefresh: () => void;
};
const owns = (e: Edge) =>
  ['owns', 'entity.parent', 'entity.ultimate_parent'].includes(e.kind);
const board = (e: Edge) => ['common_director', 'director_of'].includes(e.kind);
const relation = (e: Edge) =>
  owns(e)
    ? 'owns' + (e.value ? ' ' + e.value + (e.unit ?? '%') + ' of' : '')
    : e.kind === 'common_director'
      ? 'shares a director with'
      : e.kind.replaceAll('_', ' ');
type Node = { id: string; x: number; y: number; edge?: Edge };
type Link = { edge: Edge; path: string };
function layout(view: View, network: boolean) {
  const id = view.center;
  const nodes: Node[] = [];
  const links: Link[] = [];
  const edges = view.edges.filter(e => e.src === id || e.dst === id);
  if (network) {
    const ids = [...new Set(view.edges.flatMap(e => [e.src, e.dst]))].filter(
      item => item !== id,
    );
    const size = Math.max(800, ids.length * 100);
    const middle = size / 2;
    nodes.push({ id, x: middle, y: middle });
    ids.forEach((other, i) => {
      const angle = (2 * Math.PI * i) / ids.length;
      nodes.push({
        id: other,
        x: middle + (middle - 130) * Math.cos(angle),
        y: middle + (middle - 80) * Math.sin(angle),
        edge: view.edges.find(e => e.src === other || e.dst === other),
      });
    });
    for (const edge of view.edges) {
      const a = nodes.find(n => n.id === edge.src),
        b = nodes.find(n => n.id === edge.dst);
      if (a && b)
        links.push({
          edge,
          path: 'M' + a.x + ' ' + a.y + ' L' + b.x + ' ' + b.y,
        });
    }
    return { nodes, links, width: size, height: size };
  }
  const owners = edges.filter(e => owns(e) && e.dst === id);
  const children = edges.filter(e => owns(e) && e.src === id);
  const others = edges.filter(board);
  const rows = Math.max(3, owners.length, children.length);
  const mid = 264 + Math.max(0, rows - 4) * 38;
  nodes.push({ id, x: 434, y: mid });
  for (const [i, group] of [owners, children].entries()) {
    group.forEach((edge, j) => {
      const x = i ? 726 : 142;
      const y = mid + (j - (group.length - 1) / 2) * 76;
      nodes.push({ id: i ? edge.dst : edge.src, x, y, edge });
      links.push({
        edge,
        path: 'M434 ' + mid + ' H' + (i ? 580 : 288) + ' V' + y + ' H' + x,
      });
    });
  }
  const base = mid + Math.max(272, rows * 38 + 120);
  others.forEach((edge, i) => {
    const x = 142 + (i % 3) * 292;
    const y = base + Math.floor(i / 3) * 102;
    nodes.push({ id: edge.src === id ? edge.dst : edge.src, x, y, edge });
    links.push({
      edge,
      path: 'M434 ' + mid + ' V' + (base - 92) + ' H' + x + ' V' + y,
    });
  });
  return {
    nodes,
    links,
    width: 868,
    height: base + Math.ceil(others.length / 3) * 102 + 50,
    base: others.length ? base : undefined,
  };
}

export function Graph({
  id,
  notices,
  onActivity,
  onPlan,
  openCompany,
  onRefresh,
}: Props) {
  const [center, focus] = useState(id);
  const [view, set] = useState<View>();
  const [pending, queue] = useState<ModelEdgeReview[]>([]);
  const [edgeId, pick] = useState('');
  const [mode, change] = useState<'Lanes' | 'Network'>('Lanes');
  const [lanes, filterLanes] = useState('both');
  const [collapsed, collapse] = useState<string[]>([]);
  const [hops, depth] = useState(1);
  const [add, show] = useState(false);
  const [error, fail] = useState('');
  const [message, notice] = useState('');
  const [revision, refresh] = useState(0);
  const [busy, wait] = useState(false);
  useEffect(() => {
    let live = true;
    void Promise.all([
      invoke<View>('graph_lanes', { entityId: center, hops }),
      listModelEdgeReviews(),
    ])
      .then(([data, reviews]) => {
        if (live) {
          set(data);
          queue(reviews);
          fail('');
        }
      })
      .catch(e => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
    };
  }, [center, hops, revision]);
  async function act(fn: () => Promise<void>) {
    if (busy) return;
    wait(true);
    fail('');
    notice('');
    try {
      await fn();
      refresh(v => v + 1);
      onRefresh();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  const network = mode === 'Network';
  const diagram =
    view && !network && lanes !== 'both'
      ? { ...view, edges: view.edges.filter(lanes === 'board' ? board : owns) }
      : view;
  const graph = diagram && layout(diagram, network);
  const entity = (id: string) => view?.entities.find(n => n.id === id);
  const name = (id: string) => entity(id)?.name ?? id;
  const selected = view?.edges.find(e => e.id === edgeId);
  const company = view?.center ?? '';
  const openHits = new Set(
    view?.matches.filter(m => m.decision === null).map(m => m.entityId),
  );
  const owningEdge = (entityId: string) =>
    view?.edges.find(e => e.src === company && e.dst === entityId && owns(e));
  const firstHit = view?.matches.find(
    m => !collapsed.includes(m.fingerprint) && m.decision === null,
  );
  const marked = selected || (firstHit && owningEdge(firstHit.entityId));
  const comparison =
    selected &&
    view?.matches.find(
      m =>
        m.entityId === selected.dst &&
        selected.src === company &&
        owns(selected),
    );
  const matches =
    view?.matches
      .filter(m => !collapsed.includes(m.fingerprint))
      .sort(
        (a, b) =>
          Number(comparison === b) - Number(comparison === a) ||
          Number(a.decision !== null) - Number(b.decision !== null),
      ) ?? [];
  function selectEdge(edge: Edge) {
    pick(edge.id);
    collapse(items =>
      items.filter(
        key =>
          !view?.matches.some(
            m =>
              m.fingerprint === key &&
              (m.entityId === edge.src || m.entityId === edge.dst),
          ),
      ),
    );
  }
  const selectCenter = (id: string) => {
    collapse([]);
    focus(id);
    pick('');
    notice('');
  };
  const review = (r: ModelEdgeReview, confirmed: boolean) =>
    void act(async () => {
      await reviewModelEdge(r.reviewKey, confirmed ? 'confirmed' : 'rejected');
      pick('');
    });
  return (
    <>
      <TopBar
        title="Graph"
        meta={
          company
            ? name(company) + ' · Ownership and board'
            : 'Ownership and board'
        }
        notices={notices}
        onActivity={onActivity}
      >
        <SegmentedControl
          label="Graph layout"
          value={mode}
          onChange={change}
          options={[
            { value: 'Lanes', label: 'Lanes' },
            { value: 'Network', label: 'Network' },
          ]}
        />
        {!network && (
          <select
            aria-label="Relationships"
            className="graph-picker"
            value={lanes}
            onChange={e => {
              filterLanes(e.target.value);
              pick('');
            }}
          >
            <option value="both">Ownership, board</option>
            <option value="owns">Ownership</option>
            <option value="board">Board</option>
          </select>
        )}
        {network && (
          <select
            className="graph-picker"
            aria-label="Steps from company"
            value={hops}
            onChange={e => depth(Number(e.target.value))}
          >
            {[1, 2, 3].map(n => (
              <option value={n} key={n}>
                {n} hop{n > 1 ? 's' : ''}
              </option>
            ))}
          </select>
        )}
        <select
          className="graph-picker"
          aria-label="Company"
          value={company}
          onChange={e => selectCenter(e.target.value)}
        >
          {view?.entities.map(e => (
            <option key={e.id} value={e.id}>
              {e.name}
            </option>
          ))}
        </select>
        <IconButton label="Add relationship" onClick={() => show(true)}>
          <Plus />
        </IconButton>
      </TopBar>
      {(error || message) && (
        <p role={error ? 'alert' : 'status'} className="table-note">
          {error || message}
        </p>
      )}
      {graph && view && (
        <div className="graph-layout">
          <div className="graph-pane">
            {company ? (
              <div
                className="graph-map"
                style={{
                  minHeight: graph.height,
                  minWidth: network ? graph.width : 660,
                }}
              >
                {!network && (
                  <div className="graph-labels type-mono-meta">
                    <span>{lanes !== 'board' && 'Owned by'}</span>
                    <span>Company</span>
                    <span>{lanes !== 'board' && 'Owns'}</span>
                  </div>
                )}
                <svg
                  viewBox={'0 0 ' + graph.width + ' ' + graph.height}
                  preserveAspectRatio="none"
                  style={{ height: graph.height }}
                >
                  {graph.links.map(({ edge, path }) => (
                    <g
                      key={edge.id}
                      role="button"
                      aria-label={
                        name(edge.src) +
                        ' ' +
                        relation(edge) +
                        ' ' +
                        name(edge.dst)
                      }
                      tabIndex={0}
                      onClick={() => selectEdge(edge)}
                      onKeyDown={e => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          selectEdge(edge);
                        }
                      }}
                      data-selected={edge.id === marked?.id}
                      data-model={edge.model}
                    >
                      <path d={path} />
                      <path d={path} className="graph-hit" />
                    </g>
                  ))}
                </svg>
                {graph.base && (
                  <span
                    className="graph-board type-mono-meta"
                    style={{ top: graph.base - 60 }}
                  >
                    Where its directors also sit
                  </span>
                )}
                {graph.nodes.map(({ id, x, y, edge }) => (
                  <button
                    className="graph-node"
                    key={id + '/' + (edge?.id ?? 'center')}
                    title={name(id)}
                    data-review={openHits.has(id)}
                    style={{ top: y, left: (x / graph.width) * 100 + '%' }}
                    data-center={!edge}
                    data-model={edge?.model}
                    data-picked={!!edge && edge.id === marked?.id}
                    onClick={() => (edge ? selectEdge(edge) : openCompany(id))}
                  >
                    <strong>{name(id)}</strong>
                    {openHits.has(id) && (
                      <TriangleAlert aria-label="Name match needs review" />
                    )}
                    <small>
                      {[
                        entity(id)?.identifier,
                        edge?.kind === 'common_director'
                          ? 'Shared director'
                          : null,
                        edge?.model ? 'Model reading' : edge?.source,
                        entity(id)?.held ? 'Watchlist' : '',
                      ]
                        .filter(Boolean)
                        .join(' · ') || id}
                    </small>
                    {edge?.value && owns(edge) && !network && (
                      <code data-from={x < graph.width / 2}>
                        {edge.value}
                        {edge.unit ?? '%'}
                      </code>
                    )}
                  </button>
                ))}
                {!graph.links.length && (
                  <p className="graph-quiet">
                    No connections in this view. Add evidence or switch to
                    Network.
                  </p>
                )}
              </div>
            ) : (
              <EmptyState
                title="No companies yet"
                detail="Add a watchlist company or a filing to explore connections."
              />
            )}
            <div className="graph-legend">
              <i />
              From a register or filing <i />
              Model reading, waits for review
            </div>
          </div>
          <aside className="graph-detail">
            {selected &&
              (!comparison || collapsed.includes(comparison.fingerprint)) && (
                <section>
                  <header>
                    <Tag>
                      {selected.model ? 'Model reading' : selected.source}
                    </Tag>
                    <IconButton label="Close detail" onClick={() => pick('')}>
                      <X />
                    </IconButton>
                  </header>
                  <h2>
                    {name(selected.src)} {relation(selected)}{' '}
                    {name(selected.dst)}
                  </h2>
                  <p>{selected.detail}</p>
                  <small>
                    {selected.source} · page {selected.page}
                  </small>
                  {view.documents.some(
                    d => d.id === selected.document && d.pages,
                  ) && (
                    <EvidencePdfPreview
                      citation={{
                        documentId: selected.document,
                        backendRecordId: selected.id,
                        page: selected.page,
                        recordAsOf: '',
                        bbox: { x1: 0, x2: 0, y1: 0, y2: 0 },
                      }}
                      width={268}
                    />
                  )}
                  {[selected.src, selected.dst]
                    .filter(v => v !== company && entity(v))
                    .map(v => (
                      <Button key={v} onClick={() => selectCenter(v)}>
                        Explore {name(v)}
                      </Button>
                    ))}
                </section>
              )}
            {!!view.staleLists?.length && (
              <section>
                <VerdictChip tone="disputed">Out of date</VerdictChip>
                <p>
                  Refresh{' '}
                  {view.staleLists
                    .map(id => (id === 'ofac' ? 'OFAC' : 'UN'))
                    .join(' and ')}{' '}
                  in Sources before relying on the matches.
                </p>
              </section>
            )}
            {matches.map(m => {
              const parent = owningEdge(m.entityId);
              const list = m.source === 'ofac' ? 'OFAC' : 'UN';
              return (
                <section key={m.fingerprint} className="graph-match">
                  <header>
                    <VerdictChip
                      tone={
                        m.decision === null
                          ? 'disputed'
                          : m.decision
                            ? 'contradicted'
                            : 'supported'
                      }
                    >
                      {m.decision === null
                        ? 'Review'
                        : m.decision
                          ? 'Same entity'
                          : 'Different entity'}
                    </VerdictChip>
                    <IconButton
                      label={'Close comparison for ' + name(m.entityId)}
                      onClick={() => collapse(keys => [...keys, m.fingerprint])}
                    >
                      <X />
                    </IconButton>
                  </header>
                  <h2>
                    {parent ? (
                      <>
                        {parent.model && 'Unconfirmed link · '}
                        {name(parent.src)} {relation(parent)} {name(m.entityId)}
                      </>
                    ) : (
                      name(m.entityId) + ' · ' + list
                    )}
                  </h2>
                  {view.listTimes?.[m.source] && (
                    <small>
                      List saved{' '}
                      {new Date(
                        view.listTimes[m.source] * 1000,
                      ).toLocaleString()}{' '}
                      · {m.recordId}
                    </small>
                  )}
                  <p>
                    The name of {name(m.entityId)} matches a name on the {list}{' '}
                    list. Compare the other identifiers before deciding.
                  </p>
                  <table>
                    <thead>
                      <tr>
                        <th />
                        <th>Your entity</th>
                        <th>List entry</th>
                      </tr>
                    </thead>
                    <tbody>
                      {['name', 'country', 'registered', 'identifier'].map(
                        key => (
                          <tr key={key}>
                            <th>{key}</th>
                            <td>{m.company[key] ?? 'Unknown'}</td>
                            <td
                              data-different={
                                m.company[key] != null &&
                                m.entry[key] != null &&
                                String(m.company[key]).trim().toLowerCase() !==
                                  String(m.entry[key]).trim().toLowerCase()
                              }
                            >
                              {m.entry[key] ?? 'Unknown'}
                            </td>
                          </tr>
                        ),
                      )}
                    </tbody>
                  </table>
                  {[false, true].map(same => (
                    <Button
                      key={String(same)}
                      disabled={busy || same === m.decision}
                      variant={same ? 'secondary' : 'primary'}
                      onClick={() =>
                        void act(async () => {
                          await invoke('sanction_match_review', {
                            entityId: m.entityId,
                            fingerprint: m.fingerprint,
                            same,
                          });
                        })
                      }
                    >
                      {same ? 'Same entity' : 'Not the same entity'}
                    </Button>
                  ))}
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() =>
                      void act(async () => {
                        await onPlan(
                          'Ask the registrar for the registration year and identifier of ' +
                            name(m.entityId) +
                            ' to resolve the ' +
                            list +
                            ' name match.',
                        );
                        notice('Added to your call plan. No call placed.');
                      })
                    }
                  >
                    <Phone />
                    Ask the registrar by phone
                  </Button>
                  {parent && (
                    <details>
                      <summary>Relationship evidence</summary>
                      <p>{parent.detail}</p>
                      <small>
                        {parent.source}
                        {parent.page > 0 ? ' · page ' + parent.page : ''}
                      </small>
                      {parent.page > 0 &&
                        view.documents.some(
                          d => d.id === parent.document && d.pages,
                        ) && (
                          <EvidencePdfPreview
                            citation={{
                              documentId: parent.document,
                              backendRecordId: parent.id,
                              page: parent.page,
                              recordAsOf: '',
                              bbox: { x1: 0, x2: 0, y1: 0, y2: 0 },
                            }}
                            width={268}
                          />
                        )}
                      <Button onClick={() => selectCenter(m.entityId)}>
                        Explore {name(m.entityId)}
                      </Button>
                    </details>
                  )}
                </section>
              );
            })}
            {matches.length < view.matches.length && (
              <Button variant="ghost" onClick={() => collapse([])}>
                Show all name matches ({view.matches.length})
              </Button>
            )}
            {!matches.length && !selected && company && (
              <section>
                <h2>{name(company)}</h2>
                <p>Select a company or connection to inspect its evidence.</p>
                <Button onClick={() => openCompany(company)}>
                  Open company
                </Button>
              </section>
            )}
            <section>
              <header>
                <strong>Edges waiting for review</strong>
                <Tag>{pending.length}</Tag>
              </header>
              {pending.map(r => (
                <div className="graph-review" key={r.reviewKey}>
                  <button
                    onClick={() => {
                      focus(r.sourceId);
                      pick('edge/' + r.edgeId);
                    }}
                  >
                    {r.sourceName} · {r.kind.replaceAll('_', ' ')} ·{' '}
                    {r.targetName}
                    <small>
                      {r.verbatim} · page {r.citation.page}
                    </small>
                  </button>
                  <IconButton
                    disabled={busy}
                    label="Accept relationship"
                    onClick={() => review(r, true)}
                  >
                    <Check />
                  </IconButton>
                  <IconButton
                    disabled={busy}
                    label="Reject relationship"
                    onClick={() => review(r, false)}
                  >
                    <X />
                  </IconButton>
                </div>
              ))}
            </section>
          </aside>
        </div>
      )}
      {view && add && (
        <Dialog title="Add relationship" onClose={() => show(false)}>
          <form
            className="workflow-fields"
            onSubmit={e => {
              e.preventDefault();
              const data = new FormData(e.currentTarget);
              void act(async () => {
                await invoke('graph_add_edge', {
                  ...Object.fromEntries(data),
                  percent: data.get('percent') || null,
                  page: Number(data.get('page')),
                });
                show(false);
                change('Network');
                selectCenter(String(data.get('src')));
              });
            }}
          >
            {['src', 'kind', 'dst'].map(k => (
              <select
                key={k}
                required
                name={k}
                aria-label={k}
                defaultValue={k === 'src' ? company : ''}
              >
                {k === 'kind'
                  ? [
                      'owns',
                      'director_of',
                      'guarantees',
                      'counterparty_in',
                    ].map(v => (
                      <option key={v} value={v}>
                        {v.replaceAll('_', ' ')}
                      </option>
                    ))
                  : view.entities.map(e => (
                      <option key={e.id} value={e.id}>
                        {e.name}
                      </option>
                    ))}
              </select>
            ))}
            <input
              name="percent"
              placeholder="Ownership percentage, if known"
            />
            <select name="document" required aria-label="Source document">
              {view.documents
                .filter(d => d.pages)
                .map(d => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
            </select>
            <input
              name="page"
              type="number"
              min={1}
              required
              placeholder="Page"
            />
            <textarea
              name="note"
              required
              placeholder="Evidence on this page"
            />
            {error && <p role="alert">{error}</p>}
            <Button type="submit" variant="primary" disabled={busy}>
              Add relationship
            </Button>
          </form>
        </Dialog>
      )}
    </>
  );
}
