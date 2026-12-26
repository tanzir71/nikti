import type { ArtifactKind, ArtifactSummary, DocumentChange, FollowUp } from '@contracts/index';
import { Download, ExternalLink, SlidersHorizontal } from 'lucide-react';
import { useEffect, useState } from 'react';

import {
  getArtifactPreview,
  getDocumentInfo,
  planFollowUps,
  reviseDocument,
  type DocumentArtifactInfo,
} from '@/lib/ipc';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';

interface DocumentCardProps {
  threadId?: string;
  artifact: ArtifactSummary;
  showFollowUps?: boolean;
  onOpen: (artifactId: string) => void;
  onArtifactsChanged?: () => void;
  onDocumentState?: (isDocument: boolean) => void;
}

const exportKinds: ArtifactKind[] = ['pdf', 'docx', 'xlsx', 'pptx', 'markdown'];

export function DocumentCard({ threadId, artifact, showFollowUps = false, onOpen, onArtifactsChanged, onDocumentState }: DocumentCardProps) {
  const [info, setInfo] = useState<DocumentArtifactInfo | null | undefined>(undefined);
  const [thumbnail, setThumbnail] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [followUps, setFollowUps] = useState<FollowUp[]>([]);

  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;
    setInfo(undefined);
    setThumbnail(null);
    getDocumentInfo(artifact.id)
      .then(async (nextInfo) => {
        if (!active) return;
        setInfo(nextInfo);
        onDocumentState?.(nextInfo !== null);
        if (!nextInfo) return;
        try {
          const bytes = await getArtifactPreview(artifact.id);
          if (!active) return;
          objectUrl = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'image/png' }));
          setThumbnail(objectUrl);
        } catch {
          if (active) setThumbnail('');
        }
      })
      .catch(() => {
        if (active) {
          setInfo(null);
          onDocumentState?.(false);
        }
      });
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [artifact.id, onDocumentState]);

  useEffect(() => {
    if (!threadId || !showFollowUps || !info) {
      setFollowUps([]);
      return;
    }
    let active = true;
    planFollowUps(threadId, { kind: 'artifact', artifactId: artifact.id })
      .then((items) => { if (active) setFollowUps(items); })
      .catch((reason: unknown) => { if (active) setError(reason instanceof Error ? reason.message : String(reason)); });
    return () => { active = false; };
  }, [artifact.id, info, showFollowUps, threadId]);

  async function apply(change: DocumentChange) {
    setBusy(true);
    setError(null);
    try {
      const next = await reviseDocument(artifact.id, change);
      onArtifactsChanged?.();
      onOpen(next.id);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  if (!info) return null;
  return (
    <article className="thread-document-card">
      <button className="thread-document-thumbnail" type="button" onClick={() => onOpen(artifact.id)} aria-label={`Open ${artifact.title}`}>
        {thumbnail ? <img src={thumbnail} alt={`First page of ${artifact.title}`} /> : <span>Preview unavailable</span>}
      </button>
      <div className="thread-document-card-body">
        <span className="thread-document-template">{label(info.template)} · v{info.version}</span>
        <strong>{artifact.title}</strong>
        <small>{info.pageCount ?? '—'} pages · {info.citationCount} citations · {info.claimsDropped} dropped · {info.openQuestions} open questions</small>
        {error && <p role="alert">{error}</p>}
        <div className="thread-document-actions">
          <button type="button" disabled={busy} onClick={() => onOpen(artifact.id)}><ExternalLink />Open</button>
          <label><Download /><span className="sr-only">Export</span><select aria-label="Export document" disabled={busy} value="" onChange={(event) => {
            const kind = event.target.value as ArtifactKind;
            event.currentTarget.value = '';
            if (kind) void apply({ change: 'export', kind });
          }}><option value="">Export…</option>{exportKinds.filter((kind) => kind !== artifact.kind).map((kind) => <option key={kind} value={kind}>{kind.toUpperCase()}</option>)}</select></label>
          <label><SlidersHorizontal /><span className="sr-only">Refine</span><select aria-label="Refine document" disabled={busy} value="" onChange={(event) => {
            const action = event.target.value;
            event.currentTarget.value = '';
            if (action === 'board') void apply({ change: 'switch_template', template: 'board_deck' });
            if (action === 'bilingual') void apply({ change: 'set_options', options: { ...info.options, language: 'bilingual' } });
            if (action === 'shorten') void apply({ change: 'shorten' });
          }}><option value="">Refine…</option><option value="board">Switch to board deck</option><option value="bilingual">Make bilingual</option><option value="shorten">Shorten</option></select></label>
        </div>
      </div>
      {threadId && showFollowUps && <FollowUpBar threadId={threadId} anchorId={artifact.id} followUps={followUps} latest />}
    </article>
  );
}

function label(value: string) {
  return value.replaceAll('_', ' ').replace(/\b\w/g, (character) => character.toUpperCase());
}
