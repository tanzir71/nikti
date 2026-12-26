import { useEffect, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';
import { X } from 'lucide-react';
import { traceValue } from '@/lib/ipc';
import { ValueTrace } from '@/features/trace/value-trace';
import type { Citation, ValueTrace as Trace } from '@contracts/index';
import type { OpenDocument } from '@/modules/library/reader-target';
import { Dialog, IconButton, Panel } from '@/ui';

export interface Figure {
  id: string;
  company: string;
  name: string;
  model: string;
  label: string;
  period: string;
  value: string;
  unit: string | null;
  scale: number | null;
  source: string;
  document: string;
  page: number;
  restated: boolean;
  basis: string;
  currency: string;
  inputs: string[];
}

interface Explanation {
  figure: Figure;
  formula: string;
  inputs: Figure[];
  claims: number;
  reports: string[];
  comparisons: string[];
  statement?: string;
}

export function amount(f: Pick<Figure, 'value' | 'unit' | 'scale'>) {
  const unit = f.unit ?? '';
  const suffix = f.scale ? ' × 10^' + f.scale : '';
  const groups = f.value.replace(
    /^(-?)(\d+)(\.\d+)?$/,
    (_, sign, whole, decimal) =>
      sign + whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',') + (decimal ?? ''),
  );
  return [groups + suffix, unit].filter(Boolean).join(unit === '%' ? '' : ' ');
}

export function NumberCard({
  id,
  citation,
  onClose,
  openDocument,
}: {
  id: string;
  citation?: Citation;
  openDocument?: OpenDocument;
  onClose?: () => void;
}) {
  const [data, setData] = useState<Explanation>();
  const [trace, setTrace] = useState<Trace | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let current = true;
    setData(undefined);
    setTrace(null);
    setError('');
    void invoke<Explanation>('explain_value', {
      factId: id,
      ...(citation && { citation }),
    })
      .then(value => {
        if (!current) return;
        setData(value);
        if (
          !value.figure.id.startsWith('assertion/') &&
          !value.figure.id.startsWith('source/') &&
          !value.figure.id.startsWith('margin/')
        ) {
          void traceValue(value.figure.id, 'portfolio')
            .then(t => {
              if (current) setTrace(t);
            })
            .catch(() => undefined);
        }
      })
      .catch(reason => {
        if (current) setError(String(reason));
      });
    return () => {
      current = false;
    };
  }, [id, citation]);
  return (
    <section className="number-card">
      <header>
        <strong>{data && amount(data.figure)}</strong>How this number was made
        {onClose && (
          <IconButton label="Close explanation" onClick={onClose}>
            <X />
          </IconButton>
        )}
      </header>
      {error && <p role="alert">{error}</p>}
      {error && citation && openDocument && (
        <button
          type="button"
          className="figure-link"
          onClick={() =>
            openDocument(
              citation.documentId,
              citation.page > 0 ? citation.page : undefined,
              citation.backendRecordId,
              { bbox: citation.bbox },
            )
          }
        >
          Open cited source
        </button>
      )}
      {!data && !error && <p>Opening source…</p>}
      {data && (
        <dl>
          <dt>Read from</dt>
          <dd>
            {data.statement && (
              <blockquote dir="auto">“{data.statement}”</blockquote>
            )}
            {(data.inputs.length ? data.inputs : [data.figure]).map(item => (
              <p key={item.id} dir="auto">
                {openDocument ? (
                  <button
                    type="button"
                    className="figure-link"
                    title={
                      item.page > 0
                        ? 'Open page ' + item.page
                        : 'Open saved source'
                    }
                    onClick={() =>
                      openDocument(
                        item.document,
                        item.page > 0 ? item.page : undefined,
                        item.id.replace(/^record\//, ''),
                        {
                          figure: item.value,
                          text: data.inputs.length ? undefined : data.statement,
                          bbox:
                            !data.inputs.length &&
                            citation?.documentId === item.document &&
                            citation.page === item.page
                              ? citation.bbox
                              : undefined,
                        },
                      )
                    }
                  >
                    <SourceLine item={item} />
                  </button>
                ) : (
                  <SourceLine item={item} />
                )}
              </p>
            ))}
          </dd>
          <dt>Calculated</dt>
          <dd>{data.formula}</dd>
          <dt>Cross-checked</dt>
          <dd>
            {data.comparisons.length
              ? data.comparisons.map((line, i) => (
                  <p key={i} dir="auto">
                    {line}
                  </p>
                ))
              : 'No other comparable source.'}
          </dd>
          <dt>Used in</dt>
          <dd>
            {data.claims} related {data.claims === 1 ? 'claim' : 'claims'} ·{' '}
            {data.reports.length}{' '}
            {data.reports.length === 1 ? 'report' : 'reports'}
            {data.reports.map((title, i) => (
              <p key={i}>{title}</p>
            ))}
          </dd>
        </dl>
      )}
      {trace && (
        <details>
          <summary>Value trace</summary>
          <ValueTrace trace={trace} layer="portfolio" />
        </details>
      )}
    </section>
  );
}

function SourceLine({ item }: { item: Figure }) {
  return (
    <>
      {item.source}
      {item.page > 0 && ' · page ' + item.page} · {item.label} {amount(item)}
    </>
  );
}

export function ExplainDialog({
  id,
  citation,
  onClose,
  openDocument,
}: {
  id: string;
  citation?: Citation;
  openDocument?: OpenDocument;
  onClose: () => void;
}) {
  return (
    <Dialog title="Source details" onClose={onClose}>
      <Panel.Body>
        <NumberCard
          id={id}
          citation={citation}
          openDocument={
            openDocument &&
            ((id, page, record, mark) => {
              onClose();
              openDocument(id, page, record, mark);
            })
          }
        />
      </Panel.Body>
    </Dialog>
  );
}
