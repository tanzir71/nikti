import type { ArtifactSummary, FollowUp } from '@contracts/index';
import { FileOutput } from 'lucide-react';
import { useEffect, useState } from 'react';

import { DocumentCard } from '@/components/documents/document-card';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { planFollowUps } from '@/lib/ipc';

export function ArtifactChip({ threadId, artifact, showFollowUps = false, onOpen, onArtifactsChanged }: { threadId: string; artifact: ArtifactSummary; showFollowUps?: boolean; onOpen: (artifactId: string) => void; onArtifactsChanged?: () => void }) {
  if (artifact.kind === 'png' || artifact.kind === 'svg') return null;
  return (
    <DocumentOrArtifact threadId={threadId} artifact={artifact} showFollowUps={showFollowUps} onOpen={onOpen} onArtifactsChanged={onArtifactsChanged} />
  );
}

function DocumentOrArtifact({ threadId, artifact, showFollowUps, onOpen, onArtifactsChanged }: { threadId: string; artifact: ArtifactSummary; showFollowUps: boolean; onOpen: (artifactId: string) => void; onArtifactsChanged?: () => void }) {
  const [isDocument, setIsDocument] = useState<boolean | null>(null);
  const [followUps, setFollowUps] = useState<FollowUp[]>([]);
  useEffect(() => {
    if (!showFollowUps || isDocument !== false) {
      setFollowUps([]);
      return;
    }
    let active = true;
    planFollowUps(threadId, { kind: 'artifact', artifactId: artifact.id })
      .then((items) => { if (active) setFollowUps(items); })
      .catch(() => { if (active) setFollowUps([]); });
    return () => { active = false; };
  }, [artifact.id, isDocument, showFollowUps, threadId]);
  return <>
    <DocumentCard threadId={threadId} artifact={artifact} showFollowUps={showFollowUps} onOpen={onOpen} onArtifactsChanged={onArtifactsChanged} onDocumentState={setIsDocument} />
    {isDocument !== true && <>
      <button type="button" className="thread-artifact-chip" onClick={() => onOpen(artifact.id)}>
        <FileOutput />
        <span><strong>{artifact.title}</strong><small>{artifact.kind.toUpperCase()} · {formatBytes(artifact.byteLen)}</small></span>
      </button>
      {showFollowUps && isDocument === false && <FollowUpBar threadId={threadId} anchorId={artifact.id} followUps={followUps} latest />}
    </>}
  </>;
}

function formatBytes(value: number) {
  if (value < 1_024) return `${value} B`;
  if (value < 1_048_576) return `${Math.round(value / 1_024)} KB`;
  return `${(value / 1_048_576).toFixed(1)} MB`;
}
