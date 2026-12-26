import type { Artifact, ArtifactSummary } from '@contracts/index';
import { useEffect, useState } from 'react';

import { ArtifactChip } from '@/components/threads/artifact-chip';
import { DatasetTable } from '@/components/threads/dataset-table';
import { getArtifact, getDocumentInfo } from '@/lib/ipc';

interface SkillResultProps {
  threadId: string;
  artifacts: ArtifactSummary[];
  onArtifact: (artifactId: string) => void;
  onEvidence?: (cardId: string) => void;
  onArtifactsChanged?: () => void;
}

export function SkillResult({ threadId, artifacts, onArtifact, onEvidence, onArtifactsChanged }: SkillResultProps) {
  const [artifact, setArtifact] = useState<Artifact | null>(null);
  const [isDocument, setIsDocument] = useState<boolean | null>(null);
  useEffect(() => {
    let active = true;
    const first = artifacts[0];
    if (!first) return;
    Promise.all([getArtifact(first.id), getDocumentInfo(first.id)])
      .then(([value, info]) => { if (active) { setArtifact(value); setIsDocument(info !== null); } })
      .catch(() => { if (active) setIsDocument(false); });
    return () => { active = false; };
  }, [artifacts]);
  return (
    <section className="thread-skill-result">
      {artifact && isDocument === false && <DatasetTable dataset={artifact.dataset} onEvidence={onEvidence} />}
      <div className="thread-artifact-chips">
        {artifacts.map((item, index) => <ArtifactChip key={item.id} threadId={threadId} artifact={item} showFollowUps={index === 0} onOpen={onArtifact} onArtifactsChanged={onArtifactsChanged} />)}
      </div>
    </section>
  );
}
