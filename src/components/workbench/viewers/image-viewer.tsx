import { useEffect, useState } from 'react';

import { readArtifactBytes } from '@/lib/ipc';

export function ImageArtifactViewer({ artifactId, kind, title }: { artifactId: string; kind: 'png' | 'svg'; title: string }) {
  const [source, setSource] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    let objectUrl: string | null = null;
    readArtifactBytes(artifactId)
      .then((bytes) => {
        if (!active) return;
        objectUrl = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: kind === 'png' ? 'image/png' : 'image/svg+xml' }));
        setSource(objectUrl);
      })
      .catch(() => { if (active) setSource(''); });
    return () => {
      active = false;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [artifactId, kind]);
  if (source === null) return <p className="workbench-artifact-loading">Loading image preview…</p>;
  if (!source) return <p className="workbench-artifact-error">Image preview is unavailable.</p>;
  return <img className="workbench-image-preview" src={source} alt={title} />;
}
