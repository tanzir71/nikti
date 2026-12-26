import { Fragment, type ReactNode } from 'react';
import { Search } from 'lucide-react';
import type {
  ArtifactKind,
  ChartSpec,
  EvidenceCard,
  FollowUpAction,
} from '@contracts/index';
import { Chart } from '@/components/charts/chart';
import { Button } from '@/ui';
import { Cite } from '@/modules/threads/citations';

type Run =
  | { kind: 'text'; text: string; emphasis: string }
  | { kind: 'value'; exact: string; cite: number | null }
  | { kind: 'cite'; number: number };
type Block =
  | { block: 'paragraph'; content: Run[] }
  | {
      block: 'narrative_slot';
      content: { sentences: { text: string; insightIds: string[] }[] };
    }
  | { block: 'claims'; content: { runs: Run[]; cardIds: string[] }[] }
  | { block: 'flags'; content: { runs: Run[]; cites: number[] }[] }
  | { block: 'quote'; content: { text: string; locator: string; cite: number } }
  | { block: 'chart'; content: ChartSpec }
  | { block: 'key_values'; content: [string, Run[]][] }
  | { block: 'callout'; content: { title: string; items: Run[][] } }
  | {
      block: 'table';
      content: {
        title: string;
        columns: { label: string }[];
        rows: { cells: Run[][] }[];
        footnote: string | null;
      };
    }
  | {
      block: 'scorecard';
      content: { area: string; band: string; basis: Run[] }[];
    }
  | {
      block: 'stub';
      content: { title: string; wouldContain: string; unlock: FollowUpAction };
    }
  | { block: 'page_break' };

export type ReportSection = {
  id: string;
  title: string;
  number: string;
  state: 'filled' | 'partial' | 'stub';
  blocks: Block[];
  children: ReportSection[];
};
export type Report = {
  id: string;
  threadId: string;
  title: string;
  createdAt: string;
  kind: ArtifactKind;
  receipt: string;
  hashes: Record<number, string>;
  cards: EvidenceCard[];
  trace: {
    figures: number;
    traced: number;
    statements: [number, string][];
    issues: string[];
  };
  document: {
    template: string;
    masthead: {
      eyebrow: string;
      title: string;
      subtitle: string;
      status: string;
    };
    verification: { figuresByModel: number };
    sections: ReportSection[];
    insights: { id: string; cardIds: string[] }[];
    sources: {
      number: number;
      label: string;
      documentTitle: string;
      locator: string;
      cardId: string;
      retrievedAt: string;
    }[];
    gaps: { item: string; reason: string; resolve: string | null }[];
  };
};

export function outline(items: ReportSection[]): ReportSection[] {
  return items.flatMap(section => [section, ...outline(section.children)]);
}

export function Paper({
  report,
  onCite,
  highlighted,
  onHighlight,
  onOmit,
  onAsk,
  busy,
}: {
  report: Report;
  onCite: (n: number) => void;
  highlighted?: number | null;
  onHighlight?: (n: number | null) => void;
  onOmit: (id: string) => void;
  onAsk: (text: string) => void;
  busy: boolean;
}) {
  const doc = report.document;
  const sources = new Map(doc.sources.map(s => [s.cardId, s.number]));
  const cards = new Map(report.cards.map(card => [sources.get(card.id), card]));
  function cite(n: number | null) {
    const card = n === null ? null : cards.get(n);
    return n !== null && card ? (
      <Cite
        key={n}
        card={card}
        number={n}
        highlighted={highlighted === n}
        onHighlight={active => onHighlight?.(active ? n : null)}
        onEvidence={() => onCite(n)}
      />
    ) : null;
  }
  function references(ids: string[]) {
    return [...new Set(ids)].map(id => cite(sources.get(id) ?? null));
  }
  function runs(items: Run[]): ReactNode {
    return items.map((r, i) => (
      <Fragment key={i}>
        {r.kind === 'cite' ? (
          cite(r.number)
        ) : r.kind === 'value' ? (
          <>
            {r.exact}
            {cite(r.cite)}
          </>
        ) : (
          <span data-emphasis={r.emphasis}>{r.text}</span>
        )}
      </Fragment>
    ));
  }
  function block(item: Block) {
    switch (item.block) {
      case 'paragraph':
        return <p>{runs(item.content)}</p>;
      case 'narrative_slot': {
        const ids = item.content.sentences.flatMap(s => s.insightIds);
        return (
          <p>
            {item.content.sentences.map(s => s.text).join(' ')}
            <span className="report-cites">
              {references(
                doc.insights
                  .filter(i => ids.includes(i.id))
                  .flatMap(i => i.cardIds),
              )}
            </span>
          </p>
        );
      }
      case 'claims':
        return item.content.map((claim, i) => (
          <p key={i}>
            {runs(claim.runs)}
            {!claim.runs.some(r => r.kind === 'cite') &&
              references(claim.cardIds)}
          </p>
        ));
      case 'flags':
        return item.content.map((flag, i) => (
          <p key={i}>
            {runs(flag.runs)}
            {[...new Set(flag.cites)].map(cite)}
          </p>
        ));
      case 'chart':
        return (
          <>
            <Chart spec={item.content} />
            {references(item.content.cardIds)}
          </>
        );
      case 'quote':
        return (
          <blockquote>
            “{item.content.text}” {cite(item.content.cite)}
            <small>{item.content.locator}</small>
          </blockquote>
        );
      case 'key_values':
        return (
          <dl>
            {item.content.map(([label, items], i) => (
              <div key={i}>
                <dt>{label}</dt>
                <dd>{runs(items)}</dd>
              </div>
            ))}
          </dl>
        );
      case 'callout':
        return (
          <aside>
            <strong>{item.content.title}</strong>
            {item.content.items.map((line, i) => (
              <p key={i}>{runs(line)}</p>
            ))}
          </aside>
        );
      case 'scorecard':
        return item.content.map((score, i) => (
          <p key={i}>
            <strong>
              {score.area} · {score.band}
            </strong>{' '}
            {runs(score.basis)}
          </p>
        ));
      case 'table':
        return (
          <div className="paper-table">
            <table>
              <caption>{item.content.title}</caption>
              <thead>
                <tr>
                  {item.content.columns.map((col, i) => (
                    <th key={i}>{col.label}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {item.content.rows.map((row, i) => (
                  <tr key={i}>
                    {row.cells.map((cell, j) => (
                      <td key={j}>{runs(cell)}</td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
            {item.content.footnote}
          </div>
        );
      case 'page_break':
        return <hr />;
      case 'stub':
        return null;
    }
  }
  return (
    <article className="report-paper" dir="auto">
      <div className="type-mono-meta">
        {doc.masthead.eyebrow || doc.template.replaceAll('_', ' ')} ·{' '}
        {new Date(report.createdAt).toLocaleDateString('en-GB', {
          day: 'numeric',
          month: 'short',
          year: 'numeric',
        })}
      </div>
      <h1>{doc.masthead.title}</h1>
      {outline(doc.sections).map((s, i) => {
        const stub = s.blocks.find(b => b.block === 'stub')?.content;
        const gap = doc.gaps.find(g => g.item === s.title || g.item === s.id);
        const incomplete = !!stub || s.state !== 'filled';
        return (
          <section key={s.id} id={'paper-' + s.id} data-paper-section={s.id}>
            {(!incomplete || s.blocks.some(b => b.block !== 'stub')) &&
              (i !== 0 || !/^(?:executive )?summary$/i.test(s.title)) && (
                <h2>{s.title}</h2>
              )}
            {s.blocks.map((b, j) => (
              <Fragment key={j}>{block(b)}</Fragment>
            ))}
            {incomplete && (
              <aside className="paper-missing" data-state={s.state}>
                <header>
                  <strong>{s.title}</strong>
                  <span>{s.state === 'stub' ? 'Stub' : 'Partly ready'}</span>
                </header>
                <p>
                  {gap?.reason ||
                    stub?.wouldContain ||
                    'Some sources for this section are missing.'}{' '}
                  {gap?.resolve}
                </p>
                <Button
                  disabled={busy}
                  onClick={() =>
                    onAsk(
                      stub?.unlock.kind === 'ask'
                        ? stub.unlock.text
                        : 'Find the missing evidence for ' + s.title,
                    )
                  }
                >
                  <Search />
                  Find evidence
                </Button>
                <Button
                  disabled={busy}
                  variant="ghost"
                  onClick={() => onOmit(s.id)}
                >
                  Leave out
                </Button>
              </aside>
            )}
          </section>
        );
      })}
    </article>
  );
}
