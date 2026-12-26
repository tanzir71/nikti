import { useEffect, useState } from 'react';

import { MarkdownMessage } from '@/components/markdown/markdown-message';
import { readArtifactBytes } from '@/lib/ipc';

export function MarkdownArtifactViewer({ artifactId }: { artifactId: string }) {
  const [content, setContent] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    setContent(null);
    readArtifactBytes(artifactId)
      .then((bytes) => {
        if (active) setContent(new TextDecoder().decode(new Uint8Array(bytes)));
      })
      .catch(() => {
        if (active) setContent('Artifact preview is unavailable.');
      });
    return () => { active = false; };
  }, [artifactId]);
  return content === null
    ? <p className="workbench-artifact-loading">Loading Markdown preview…</p>
    : <MarkdownMessage content={content} />;
}
