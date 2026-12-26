import type {
  ArtifactSummary,
  EvidenceCard,
  PublicSnapshot,
} from '@contracts/index';
import { Tag } from '@/ui';
import type { EvidenceTurn } from '@/modules/threads/citations';
import {
  evidenceSummary,
  exactEvidenceValue,
} from '@/components/threads/evidence-data';
import { SourceFigure } from '@/modules/threads/source-figure';
import { ReadingPreview } from '@/modules/pilot/reading-preview';
import { useMaterials } from '@/modules/threads/materials';
import { Fragment, useState, useEffect, useRef } from 'react';

import { EvidencePdfPreview } from '@/components/evidence/evidence-pdf-preview';
import type { WorkbenchSelection } from '@/store/ui-store';
import { getPublicSnapshot } from '@/lib/ipc';

interface EvidenceRowProps {
  card: EvidenceCard;
  number?: number;
  highlighted?: boolean;
  turns: EvidenceTurn[];
  artifacts: ArtifactSummary[];
  expanded: boolean;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onJump: (messageId: string) => void;
}

export function EvidenceRow({
  card,
  number,
  highlighted,
  turns,
  artifacts,
  expanded,
  onSelect,
  onJump,
}: EvidenceRowProps) {
  const [snapshot, setSnapshot] = useState<PublicSnapshot | null>(null);
  const [snapshotError, setSnapshotError] = useState<string | null>(null);
  const [snapshotLoading, setSnapshotLoading] = useState(false);
  async function openSnapshot() {
    if (!card.citation || snapshotLoading) return;
    setSnapshotLoading(true);
    setSnapshotError(null);
    try {
      setSnapshot(await getPublicSnapshot(card.citation.documentId));
    } catch (error) {
      setSnapshotError(error instanceof Error ? error.message : String(error));
    } finally {
      setSnapshotLoading(false);
    }
  }
  const target = useRef<HTMLElement>(null);
  const { files, openDocument } = useMaterials();
  const comparison = card.id.startsWith('ledger:');
  const reading = card.id.startsWith('pilot:reading:');
  const citation = card.citation;
  const file = citation ? files[citation.documentId] : null;
  const page =
    citation?.page &&
    card.sourceKind !== 'public_dataset' &&
    file?.pages &&
    citation.page <= file.pages &&
    !/\.(xlsx|docx|wav|txt)$/i.test(file.name ?? '')
      ? citation.page
      : null;
  const kind = reading
    ? 'Table reading'
    : card.id.startsWith('ledger:statement:') && card.kind === 'chunk'
      ? 'Company statement'
      : card.sourceKind === 'derived'
        ? 'Calculated'
        : card.kind === 'fact'
          ? 'Filed figure'
          : card.kind === 'chunk' || card.kind === 'library_passage'
            ? 'Source passage'
            : sourceLabel(card.sourceKind);
  const hash = file?.hash.replace(/^sha256:/i, '');
  const readingChanged = reading && !!hash && hash !== card.id.split(':')[2];
  const date = file?.fetchedAt ? new Date(file.fetchedAt * 1000) : undefined;
  const stamp = date?.toLocaleTimeString('en-GB', {
    hour: '2-digit',
    minute: '2-digit',
  });
  const origin =
    file?.origin && file.origin !== 'Upload'
      ? file.origin
      : sourceLabel(card.sourceKind);
  const summary = evidenceSummary(card);
  const figure = card.kind === 'fact' ? exactEvidenceValue(card) : undefined;
  const openSource =
    citation &&
    !readingChanged &&
    file &&
    card.sourceKind === 'local_document' &&
    openDocument
      ? () =>
          page
            ? openDocument(
                citation.documentId,
                page,
                citation.backendRecordId,
                {
                  text: summary,
                  figure,
                  bbox: citation.bbox,
                },
              )
            : openDocument(
                citation.documentId,
                undefined,
                citation.backendRecordId,
              )
      : undefined;
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    if (highlighted || expanded)
      target.current?.scrollIntoView?.({ block: 'nearest' });
  }, [highlighted, expanded]);
  useEffect(() => {
    const row = target.current;
    if (!row || !page || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(entries => {
      if (entries.some(entry => entry.isIntersecting)) {
        setVisible(true);
        observer.disconnect();
      }
    });
    observer.observe(row);
    return () => observer.disconnect();
  }, [page]);
  return (
    <article
      ref={target}
      className={expanded ? 'expanded' : highlighted ? 'cited' : undefined}
    >
      <div className="source-overview">
        <button
          type="button"
          className="source-heading"
          aria-expanded={expanded}
          onClick={() =>
            onSelect(expanded ? null : { kind: 'card', cardId: card.id })
          }
        >
          <span className="source-number">{number ?? card.id}</span>
          <strong dir="auto">{card.label}</strong>
          <Tag outline>{kind}</Tag>
        </button>
        <small dir="auto">
          {[
            file?.name || card.seriesKey?.metric || card.asOf.slice(0, 10),
            page && 'page ' + page,
          ]
            .filter(Boolean)
            .join(' · ')}
        </small>
        {!turns.some(turn => turn.cited) && (
          <small>Considered · No verified citation</small>
        )}
        {turns.length > 1 && <small>{turns.length} turns</small>}
        <div className="source-excerpt">
          {citation && page && (visible || expanded || highlighted) && (
            <EvidencePdfPreview
              citation={citation}
              excerpt={summary}
              figure={figure}
              onOpenPage={openSource}
              thumbnail
            />
          )}
          {summary && <blockquote dir="auto">{summary}</blockquote>}
        </div>
        <footer
          className="type-mono-meta"
          title={[date?.toLocaleString(), hash].filter(Boolean).join(' · ')}
        >
          {[
            origin,
            stamp
              ? (file?.public ? 'Fetched ' : 'Indexed ') + stamp
              : card.asOf && 'As of ' + card.asOf.slice(0, 10),
            hash &&
              (/^[a-f0-9]{64}$/i.test(hash) ? 'SHA256 ' : 'Hash ') +
                hash.slice(0, 4) +
                '…' +
                hash.slice(-4),
          ]
            .filter(Boolean)
            .join(' · ')}
        </footer>
      </div>
      {expanded && (
        <div className="workbench-card-detail">
          {readingChanged ? (
            <small role="alert">
              The saved table changed after this review.
            </small>
          ) : reading && citation && hash ? (
            <ReadingPreview id={citation.documentId} hash={hash} />
          ) : (
            <dl>
              {Object.entries(card.values).map(([key, value]) => (
                <div key={key}>
                  <dt dir="auto">
                    {comparison
                      ? ((
                          {
                            V1: 'Statement',
                            V2: 'Filing',
                            V3: 'Period',
                            V4: 'Other filing',
                          } as Record<string, string>
                        )[key] ?? key)
                      : key}
                  </dt>
                  <dd dir="auto">
                    {comparison && key !== 'V3' ? (
                      <SourceFigure card={card}>{value}</SourceFigure>
                    ) : (
                      value
                    )}
                  </dd>
                </div>
              ))}
            </dl>
          )}
          <div className="workbench-link-strip">
            {openSource && (
              <button type="button" onClick={openSource}>
                {reading
                  ? 'Open cited row'
                  : page
                    ? 'Open page ' + page
                    : 'Open source'}
              </button>
            )}
            {[true, false].map(cited => {
              const matches = turns.filter(turn => turn.cited === cited);
              if (!matches.length) return null;
              return (
                <Fragment key={String(cited)}>
                  <span>{cited ? 'Cited in' : 'Considered in'}</span>
                  {matches.map(turn => (
                    <button
                      type="button"
                      key={turn.id}
                      onClick={() => onJump(turn.id)}
                    >
                      turn {turn.number}
                    </button>
                  ))}
                </Fragment>
              );
            })}
          </div>
          {card.usedBy.length > 0 && (
            <div className="workbench-link-strip">
              <span>Used by</span>
              {card.usedBy.map(artifactId => {
                const artifact = artifacts.find(item => item.id === artifactId);
                return (
                  <button
                    type="button"
                    key={artifactId}
                    onClick={() =>
                      onSelect({
                        kind: 'artifact',
                        artifactId,
                        view: 'preview',
                      })
                    }
                  >
                    {artifact?.title ?? artifactId}
                  </button>
                );
              })}
            </div>
          )}
          {citation && page && (
            <EvidencePdfPreview
              citation={citation}
              excerpt={summary}
              figure={figure}
            />
          )}
          {card.citation && card.sourceKind === 'public_dataset' && (
            <div className="public-snapshot-viewer">
              <button
                className="quiet-button"
                type="button"
                disabled={snapshotLoading}
                onClick={() => void openSnapshot()}
              >
                {snapshotLoading
                  ? 'Opening snapshot…'
                  : snapshot
                    ? 'Reload immutable snapshot'
                    : 'Open immutable snapshot'}
              </button>
              {snapshotError && <p role="alert">{snapshotError}</p>}
              {snapshot && (
                <details open>
                  <summary>
                    {snapshot.source} ·{' '}
                    {new Date(snapshot.retrievedAt * 1000).toLocaleString()}
                  </summary>
                  <span>{snapshot.url}</span>
                  <pre dir="auto">{prettySnapshot(snapshot.body)}</pre>
                </details>
              )}
            </div>
          )}
        </div>
      )}
    </article>
  );
}

function prettySnapshot(body: string) {
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return body;
  }
}

export function sourceLabel(source: EvidenceCard['sourceKind']) {
  return {
    local_document: 'Local document',
    public_dataset: 'Public dataset',
    derived: 'Derived',
  }[source];
}
