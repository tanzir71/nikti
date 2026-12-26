import { Check, CircleDashed, FileSearch, PhoneCall } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useMaterials } from './materials';

export function OpenQuestion({
  title = 'Not in what we have',
  question,
  detail,
  children,
  sources,
}: {
  title?: string;
  question?: string;
  detail: string;
  children?: ReactNode;
  sources?: ReactNode;
}) {
  const { questions, add, searchFilings } = useMaterials();
  const text = question?.trim();
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<string>();
  const [error, setError] = useState<string>();
  const added = text && (saved === text || questions.includes(text));
  async function save() {
    if (!add || !text || saving) return;
    setSaving(true);
    setError(undefined);
    try {
      await add(text);
      setSaved(text);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  }
  return (
    <section className="gap-card" aria-label="Evidence gap">
      <header>
        <CircleDashed />
        <div>
          <strong>{title}</strong>
          <p dir="auto">{detail}</p>
        </div>
      </header>
      {sources}
      {((add && text) || searchFilings || children) && (
        <div className="gap-actions">
          {add && text && (
            <button
              type="button"
              onClick={() => void save()}
              disabled={saving || !!added}
            >
              {added ? <Check /> : <PhoneCall />}
              {added
                ? 'Added to call plan'
                : saving
                  ? 'Adding…'
                  : 'Add to call plan'}
            </button>
          )}
          {searchFilings && (
            <button
              type="button"
              onClick={searchFilings}
              title="Look through filings already in the Library"
            >
              <FileSearch />
              Search older filings
            </button>
          )}
          {children}
        </div>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
