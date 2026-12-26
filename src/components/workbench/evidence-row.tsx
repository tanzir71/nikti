import type { ArtifactSummary, EvidenceCard, PublicSnapshot } from '@contracts/index';
import { ChevronDown, ChevronRight } from 'lucide-react';
import { useState } from 'react';

import { EvidencePdfPreview } from '@/components/evidence/evidence-pdf-preview';
import type { WorkbenchSelection } from '@/store/ui-store';
import { getPublicSnapshot } from '@/lib/ipc';

interface EvidenceRowProps {
  card: EvidenceCard;
  messageIds: string[];
  artifacts: ArtifactSummary[];
  expanded: boolean;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onJump: (messageId: string) => void;
}

export function EvidenceRow({ card, messageIds, artifacts, expanded, onSelect, onJump }: EvidenceRowProps) {
  const [snapshot, setSnapshot] = useState<PublicSnapshot | null>(null);
  const [snapshotError, setSnapshotError] = useState<string | null>(null);
  const [snapshotLoading, setSnapshotLoading] = useState(false);
  async function openSnapshot() {
    if (!card.citation || snapshotLoading) return;
    setSnapshotLoading(true); setSnapshotError(null);
    try { setSnapshot(await getPublicSnapshot(card.citation.documentId)); }
    catch (error) { setSnapshotError(error instanceof Error ? error.message : String(error)); }
    finally { setSnapshotLoading(false); }
  }
  return (
    <article className={expanded ? 'expanded' : undefined}>
      <button
        type="button"
        className="workbench-card-row"
        aria-expanded={expanded}
        onClick={() => onSelect(expanded ? null : { kind: 'card', cardId: card.id })}
      >
        {expanded ? <ChevronDown /> : <ChevronRight />}
        <span>
          <strong dir="auto">{card.label}</strong>
          <small>{sourceLabel(card.sourceKind)} · {new Date(card.asOf).toLocaleDateString()}</small>
        </span>
        <em>{messageIds.length} turn{messageIds.length === 1 ? '' : 's'}</em>
      </button>
      {expanded && (
        <div className="workbench-card-detail">
          <dl>
            {Object.entries(card.values).map(([key, value]) => (
              <div key={key}><dt dir="auto">{key}</dt><dd dir="auto">{value}</dd></div>
            ))}
          </dl>
          <div className="workbench-link-strip">
            <span>Cited in</span>
            {messageIds.map((messageId, index) => (
              <button type="button" key={messageId} onClick={() => onJump(messageId)}>
                turn {index + 1}
              </button>
            ))}
          </div>
          {card.usedBy.length > 0 && (
            <div className="workbench-link-strip">
              <span>Used by</span>
              {card.usedBy.map((artifactId) => {
                const artifact = artifacts.find((item) => item.id === artifactId);
                return (
                  <button
                    type="button"
                    key={artifactId}
                    onClick={() => onSelect({ kind: 'artifact', artifactId, view: 'preview' })}
                  >
                    {artifact?.title ?? artifactId}
                  </button>
                );
              })}
            </div>
          )}
          {card.citation && card.sourceKind !== 'public_dataset' && <EvidencePdfPreview citation={card.citation} />}
          {card.citation && card.sourceKind === 'public_dataset' && <div className="public-snapshot-viewer"><button className="quiet-button" type="button" disabled={snapshotLoading} onClick={() => void openSnapshot()}>{snapshotLoading ? 'Opening snapshot…' : snapshot ? 'Reload immutable snapshot' : 'Open immutable snapshot'}</button>{snapshotError && <p role="alert">{snapshotError}</p>}{snapshot && <details open><summary>{snapshot.source} · {new Date(snapshot.retrievedAt * 1000).toLocaleString()}</summary><a href={snapshot.url} target="_blank" rel="noreferrer">Provider URL</a><pre dir="auto">{prettySnapshot(snapshot.body)}</pre></details>}</div>}
        </div>
      )}
    </article>
  );
}

function prettySnapshot(body: string) {
  try { return JSON.stringify(JSON.parse(body), null, 2); }
  catch { return body; }
}

export function sourceLabel(source: EvidenceCard['sourceKind']) {
  return {
    local_document: 'Local document',
    public_dataset: 'Public dataset',
    derived: 'Derived',
  }[source];
}
