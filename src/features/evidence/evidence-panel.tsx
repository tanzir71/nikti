import { CircleAlert, FileCheck2, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { Finding, FindingNote } from '@contracts/index';
import { VerdictMark } from '@/components/verdict-mark';
import { addFindingNote, isDesktopRuntime, listFindingNotes } from '@/lib/ipc';
import { type EvidenceSelection } from '@/store/ui-store';
import { EvidencePdfPreview } from '@/features/evidence/evidence-pdf-preview';
import { errorMessage } from '@/features/shared/utils';

export function EvidencePanel({
  finding,
  selection,
  runId,
  period,
  onDismiss,
  onSelect,
  onClose,
}: {
  finding: Finding | null;
  selection: EvidenceSelection | null;
  runId: string | null;
  period: string | null;
  onDismiss: (fingerprint: string, reason: string) => Promise<void>;
  onSelect: (selection: EvidenceSelection | null) => void;
  onClose: () => void;
}) {
  const [notes, setNotes] = useState<FindingNote[]>([]);
  const [note, setNote] = useState('');
  const [dismissalReason, setDismissalReason] = useState('');
  const [saving, setSaving] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const evidenceRows = finding ? [finding.evidence.first, ...finding.evidence.rest] : [];
  const selectedRowId = selection?.kind === 'finding' ? selection.rowId : null;
  const activeRow =
    evidenceRows.find((row) => row.id === selectedRowId) ??
    evidenceRows[0] ??
    null;
  const activeCitation = activeRow?.citation ?? null;

  useEffect(() => {
    if (!finding || !isDesktopRuntime()) {
      setNotes([]);
      return;
    }
    let active = true;
    listFindingNotes(finding.fingerprint)
      .then((items) => {
        if (active) setNotes(items);
      })
      .catch((error: unknown) => {
        if (active) setActionError(errorMessage(error));
      });
    return () => {
      active = false;
    };
  }, [finding]);

  async function saveNote() {
    if (!finding || !note.trim()) return;
    setSaving(true);
    setActionError(null);
    try {
      const saved = await addFindingNote(finding.fingerprint, period, note);
      setNotes((current) => [...current, saved]);
      setNote('');
    } catch (error) {
      setActionError(errorMessage(error));
    } finally {
      setSaving(false);
    }
  }

  async function dismiss() {
    if (!finding || !runId || !dismissalReason.trim()) return;
    setSaving(true);
    setActionError(null);
    try {
      await onDismiss(finding.fingerprint, dismissalReason);
      setDismissalReason('');
    } catch (error) {
      setActionError(errorMessage(error));
    } finally {
      setSaving(false);
    }
  }

  return (
    <aside className="evidence-panel" aria-label="Evidence panel">
      <header>
        <div>
          <span className="eyebrow">Artifact panel</span>
          <h2>Evidence</h2>
        </div>
        <button className="icon-button" type="button" aria-label="Close evidence panel" onClick={onClose}>
          <X />
        </button>
      </header>
      {finding ? (
        <div className="evidence-detail">
          <div className="evidence-finding-heading">
            <div className="evidence-finding-status">
              <VerdictMark verdict={finding.verdict} />
              <span className={`finding-severity ${finding.severity}`}>
                <CircleAlert /> {finding.severity} severity
              </span>
            </div>
            <h3>{finding.headline}</h3>
            <p>{finding.rule}</p>
          </div>
          <div className="evidence-metrics">
            {Object.entries(finding.metrics).map(([label, value]) => (
              <div key={label}><span>{label.replaceAll('_', ' ')}</span><strong>{value}</strong></div>
            ))}
          </div>
          <div className="evidence-rows">
            {evidenceRows.map((row) => (
                <article
                  className={activeRow?.id === row.id ? 'active' : undefined}
                  key={row.id}
                >
                  <header>
                    <strong>Evidence row</strong>
                    <button
                      type="button"
                      onClick={() =>
                        onSelect({
                          kind: 'finding',
                          fingerprint: finding.fingerprint,
                          rowId: row.id,
                        })
                      }
                    >
                      Open page {row.citation.page}
                    </button>
                  </header>
                  {Object.entries(row.cells).map(([label, cell]) => (
                    <div className="evidence-cell" key={label}>
                      <span>{label}</span>
                      <strong>{cell.value}</strong>
                    </div>
                  ))}
                  <footer>
                    <span>Document {row.citation.documentId}</span>
                    <span>Record {row.citation.backendRecordId}</span>
                    <span>As of {new Date(row.citation.recordAsOf).toLocaleString()}</span>
                    <code>
                      [{row.citation.bbox.x1}, {row.citation.bbox.y1}, {row.citation.bbox.x2},{' '}
                      {row.citation.bbox.y2}]
                    </code>
                  </footer>
                </article>
              ))}
          </div>
          {activeCitation && (
            <EvidencePdfPreview
              key={`${activeCitation.documentId}:${activeCitation.page}:${activeCitation.backendRecordId}`}
              citation={activeCitation}
            />
          )}
          <section className="finding-review" aria-label="Finding review">
            <div>
              <strong>Analyst notes</strong>
              {notes.length === 0 ? (
                <span>No notes yet.</span>
              ) : (
                notes.map((item) => (
                  <article key={item.id}>
                    <p>{item.note}</p>
                    <small>{item.authorId} · {new Date(item.createdAt).toLocaleString()}</small>
                  </article>
                ))
              )}
              <textarea
                value={note}
                onChange={(event) => setNote(event.target.value)}
                placeholder="Add a period-specific note"
                maxLength={4000}
              />
              <button type="button" onClick={() => void saveNote()} disabled={saving || !note.trim()}>
                Add note
              </button>
            </div>
            <div>
              <strong>Dismiss this finding</strong>
              <span>It stays suppressed until the underlying evidence changes.</span>
              <input
                value={dismissalReason}
                onChange={(event) => setDismissalReason(event.target.value)}
                placeholder="Required reason"
                maxLength={1000}
              />
              <button
                className="danger-action"
                type="button"
                onClick={() => void dismiss()}
                disabled={saving || !runId || !dismissalReason.trim() || finding.lifecycle === 'dismissed'}
              >
                {finding.lifecycle === 'dismissed' ? 'Dismissed' : 'Dismiss finding'}
              </button>
            </div>
            {actionError && <p className="review-error" role="alert">{actionError}</p>}
          </section>
        </div>
      ) : (
        <div className="evidence-empty">
          <FileCheck2 />
          <h3>Nothing selected</h3>
          <p>
            Select a finding, citation, filing highlight, graph node, or backend record to inspect it here.
          </p>
          <div className="evidence-contract">
            <span>Every evidence value includes</span>
            <ul>
              <li>Document and backend record ID</li>
              <li>Page and bounding rectangle</li>
              <li>Source date and methodology</li>
            </ul>
          </div>
        </div>
      )}
    </aside>
  );
}
