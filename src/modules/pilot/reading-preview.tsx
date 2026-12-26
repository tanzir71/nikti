import { useEffect, useState } from 'react';
import { desktop } from '@/lib/ipc';
import { SavedPreview, type BrowserPreview } from './browser-preview';
import { SheetPreview, type RangeImage } from './sheet';

interface Reading {
  source: string;
  browser?: BrowserPreview | null;
  image?: RangeImage | null;
  partial: boolean;
}

// Load only saved local bytes, and only when the evidence card is expanded.
export function ReadingPreview({ id, hash }: { id: string; hash: string }) {
  const [reading, show] = useState<Reading>();
  const [failed, fail] = useState(false);
  useEffect(() => {
    let active = true;
    show(undefined);
    fail(false);
    void desktop<Reading>('saved_reading_preview', {
      document: id,
      expectedHash: hash,
    })
      .then(saved => {
        if (active) show(saved);
      })
      .catch(() => {
        if (active) fail(true);
      });
    return () => {
      active = false;
    };
  }, [id, hash]);
  if (failed)
    return <small role="alert">The saved source is no longer available.</small>;
  if (!reading) return <small>Opening saved evidence…</small>;
  return (
    <section className="saved-reading" aria-label="Saved table source">
      <bdi>{reading.source}</bdi>
      {reading.partial && (
        <small>Partial extract · Check the original for missing rows.</small>
      )}
      {reading.browser && <SavedPreview image={reading.browser} />}
      {reading.image && (
        <SheetPreview image={reading.image} label={reading.source} />
      )}
      {!reading.browser && !reading.image && (
        <small>Text only · No image was saved.</small>
      )}
    </section>
  );
}
