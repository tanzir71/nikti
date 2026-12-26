import { useEffect, useState } from 'react';
import type { Citation, CitationDetails } from '@contracts/index';
import { citationDetails, saveOriginalEvidence } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';

export function OriginalDocument({ citation }: { citation: Citation }) {
  const [details, setDetails] = useState<CitationDetails | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    let active = true;
    citationDetails(citation, 'portfolio')
      .then((result) => { if (active) setDetails(result); })
      .catch((error: unknown) => { if (active) setMessage(errorMessage(error)); });
    return () => { active = false; };
  }, [citation]);
  async function save() {
    setSaving(true);
    setMessage(null);
    try {
      const path = await saveOriginalEvidence(citation.documentId);
      if (path) setMessage(`Saved original DOCX to ${path}`);
    } catch (error) { setMessage(errorMessage(error)); }
    finally { setSaving(false); }
  }
  return <div className="original-document">
    <p>{details?.previewNote ?? 'DOCX text view. Page numbers and highlighted regions refer to reflowed text; the original Word layout is not reproduced.'}</p>
    <button type="button" onClick={() => void save()} disabled={saving || !details?.originalFilename}>
      {saving ? 'Saving…' : 'Save original DOCX'}
    </button>
    {message && <p role="status">{message}</p>}
  </div>;
}
