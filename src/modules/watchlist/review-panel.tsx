import { useState, useEffect } from 'react';
import type { Citation, Finding, FindingNote } from '@contracts/index';
import { addFindingNote, listFindingNotes, listFindings } from '@/lib/ipc';
import { Button, EmptyState, Tag, VerdictChip } from '@/ui';
import type { DeskReview } from '@/modules/desk/data';

type Explain = (id: string, citation?: Citation) => void;
export type ReviewFocus = DeskReview & {
  holding?: { id: string; name: string };
};

type ReviewPanelProps = {
  findings: Finding[];
  labelFor: (finding: Finding) => string | undefined;
  onExplain: Explain;
  onDismiss: (finding: Finding, reason: string) => Promise<void>;
  target?: ReviewFocus;
  runId: string | null;
  onLatest: () => void;
};

export function ReviewPanel({
  findings,
  labelFor,
  onExplain,
  onDismiss,
  target,
  runId,
  onLatest,
}: ReviewPanelProps) {
  // A run may no longer be the latest by the time a Desk notification opens.
  // Look up that run separately, never substitute a similar current finding.
  const historical =
    target &&
    (target.runId !== runId ||
      (target.findingId && !findings.some(f => f.id === target.findingId)))
      ? target
      : undefined;
  if (historical) {
    return (
      <SavedReview
        key={historical.runId}
        target={historical}
        onLatest={onLatest}
        labelFor={labelFor}
        onExplain={onExplain}
      />
    );
  }
  const holding = target?.holding;
  const visible = holding
    ? findings.filter(f => f.entities.includes(holding.id))
    : findings;
  return (
    <>
      {holding && (
        <div className="review-holding">
          <strong dir="auto">{holding.name}</strong>
          <Button variant="ghost" onClick={onLatest}>
            All companies
          </Button>
        </div>
      )}
      <FindingList
        key={runId ?? 'empty'}
        findings={visible}
        labelFor={labelFor}
        target={target}
        onExplain={onExplain}
        onDismiss={onDismiss}
      />
    </>
  );
}

function SavedReview({
  target,
  onLatest,
  onExplain,
  labelFor,
}: Pick<ReviewPanelProps, 'labelFor' | 'onExplain' | 'onLatest'> & {
  target: DeskReview;
}) {
  const [rows, setRows] = useState<Finding[]>();
  const [failure, setFailure] = useState('');
  const [revision, setRevision] = useState(0);
  useEffect(() => {
    let current = true;
    setFailure('');
    void listFindings(target.runId)
      .then(value => {
        if (current) setRows(value);
      })
      .catch(reason => {
        if (current) setFailure(String(reason));
      });
    return () => {
      current = false;
    };
  }, [target.runId, revision]);
  const missing =
    target.findingId && rows && !rows.some(f => f.id === target.findingId);
  const date = new Date(target.at * 1000);
  return (
    <>
      <div className="saved-sweep">
        <strong>Saved sweep</strong>
        <time dateTime={date.toISOString()}>
          {date.toLocaleString('en-GB', {
            dateStyle: 'medium',
            timeStyle: 'short',
          })}
        </time>
        <p>
          These results are from the Desk alert. The holdings and checks on the
          left are current.
        </p>
        <Button onClick={onLatest}>Show latest findings</Button>
      </div>
      {failure ? (
        <EmptyState
          title="Couldn’t open this sweep"
          detail={failure}
          action={
            <Button onClick={() => setRevision(n => n + 1)}>Try again</Button>
          }
        />
      ) : !rows ? (
        <p className="table-note" role="status">
          Opening saved findings…
        </p>
      ) : missing ? (
        <EmptyState
          title="Finding unavailable"
          detail="The saved sweep no longer contains this finding."
        />
      ) : (
        <FindingList
          findings={rows}
          labelFor={labelFor}
          target={target}
          onExplain={onExplain}
        />
      )}
    </>
  );
}

function FindingList({
  findings,
  labelFor,
  target,
  onExplain,
  onDismiss,
}: Pick<ReviewPanelProps, 'labelFor' | 'onExplain' | 'target' | 'findings'> &
  Partial<Pick<ReviewPanelProps, 'onDismiss'>>) {
  const [filter, setFilter] = useState('');
  useEffect(() => {
    setFilter('');
  }, [target]);
  const selected = findings.filter(f => !filter || filter === f.severity);
  // Keep the Desk alert next to its sweep label, then retain severity order.
  const focusIndex = target?.findingId
    ? selected.findIndex(f => f.id === target.findingId)
    : -1;
  if (focusIndex > 0) selected.unshift(...selected.splice(focusIndex, 1));
  return (
    <>
      <header>
        <strong>{onDismiss ? 'To review' : 'Saved findings'}</strong>
        <Tag>{selected.length}</Tag>
        <select
          aria-label="Severity"
          value={filter}
          onChange={event => setFilter(event.target.value)}
        >
          <option value="">Severity</option>
          <option value="high">High</option>
          <option value="medium">Medium</option>
          <option value="low">Low</option>
        </select>
      </header>
      {selected.map(f => (
        <Review
          key={f.id}
          finding={f}
          ticker={labelFor(f)}
          focus={f.id === target?.findingId ? target : undefined}
          onExplain={onExplain}
          onDismiss={onDismiss && (reason => onDismiss(f, reason))}
        />
      ))}
      {!!findings.length && !selected.length && (
        <EmptyState
          title="No findings at this severity"
          detail="Try another severity or show all findings."
          action={<Button onClick={() => setFilter('')}>Show all</Button>}
        />
      )}
      {!findings.length &&
        (onDismiss ? (
          <EmptyState
            title="Nothing to review"
            detail="Findings from a sweep appear here."
          />
        ) : (
          <EmptyState
            title="No saved findings"
            detail="This run has no saved findings."
          />
        ))}
    </>
  );
}

export function detectorName(detector: string) {
  const label = detector.replaceAll('_', ' ').replaceAll('/', ' · ');
  return label.slice(0, 1).toUpperCase() + label.slice(1);
}

function Review({
  focus,
  finding,
  ticker,
  onDismiss,
  onExplain,
}: {
  focus?: DeskReview;
  finding: Finding;
  ticker?: string;
  onDismiss?: (reason: string) => Promise<void>;
  onExplain: (id: string, citation?: Citation) => void;
}) {
  const [open, setOpen] = useState(Boolean(focus));
  useEffect(() => {
    if (!focus) return;
    setOpen(true);
  }, [focus]);
  const [notes, setNotes] = useState<FindingNote[]>([]);
  const [text, setText] = useState('');
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (!open) return;
    let active = true;
    void listFindingNotes(finding.fingerprint)
      .then(rows => {
        if (active) setNotes(rows);
      })
      .catch(e => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [open, finding.fingerprint]);
  async function save(dismiss: boolean) {
    if (!onDismiss || saving || !text.trim()) return;
    setError('');
    setSaving(true);
    try {
      if (dismiss) await onDismiss(text.trim());
      else {
        const saved = await addFindingNote(
          finding.fingerprint,
          null,
          text.trim(),
        );
        setNotes(items => [saved, ...items]);
        setText('');
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }
  return (
    <article data-focused={focus && open ? 'true' : undefined}>
      <header>
        <VerdictChip
          tone={
            finding.severity === 'high'
              ? 'contradicted'
              : finding.severity === 'medium'
                ? 'disputed'
                : 'unverified'
          }
        >
          {finding.severity[0].toUpperCase() + finding.severity.slice(1)}
        </VerdictChip>
        <code>{ticker}</code>
        {!onDismiss && <small>{finding.lifecycle.replaceAll('_', ' ')}</small>}
        <button
          className="text-action"
          aria-expanded={open}
          onClick={() => setOpen(v => !v)}
        >
          Why
        </button>
      </header>
      <p dir="auto">{finding.headline}</p>
      <small className="type-mono-meta">{detectorName(finding.detector)}</small>
      {open && (
        <section>
          <p dir="auto">{finding.rule}</p>
          {finding.why_benign.length > 0 && (
            <details>
              <summary>Other possible explanations</summary>
              {finding.why_benign.map((reason, i) => (
                <p key={i} dir="auto">
                  {reason}
                </p>
              ))}
            </details>
          )}
          {[finding.evidence.first, ...finding.evidence.rest].map(row => (
            <div key={row.id}>
              {Object.entries(row.cells).map(([label, cell]) => (
                <div key={label}>
                  {label} · <code dir="auto">{cell.value}</code>{' '}
                  <button
                    className="text-action"
                    onClick={() =>
                      onExplain(
                        'record/' + cell.citation.backendRecordId,
                        cell.citation,
                      )
                    }
                  >
                    Trace value
                  </button>
                </div>
              ))}
              <small>
                {row.citation.documentId}
                {row.citation.page > 0 && ' · page ' + row.citation.page}
              </small>
            </div>
          ))}
          {notes.map(note => (
            <p key={note.id}>
              {note.note} · {note.authorId}
            </p>
          ))}
          {onDismiss && (
            <>
              <textarea
                value={text}
                aria-label="Review note"
                placeholder="Note or reason for dismissal"
                onChange={e => setText(e.target.value)}
              />
              <div>
                <Button
                  disabled={saving || !text.trim()}
                  onClick={() => void save(false)}
                >
                  Add note
                </Button>
                <Button
                  disabled={saving || !text.trim()}
                  onClick={() => void save(true)}
                >
                  Dismiss
                </Button>
              </div>
            </>
          )}
          {error && <p role="alert">{error}</p>}
        </section>
      )}
    </article>
  );
}
