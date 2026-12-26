import {
  aggregateCards,
  cardIdentity,
  useCitations,
} from '@/modules/threads/citations';
import type {
  ArtifactSummary,
  BlindSpot,
  ThreadMessage,
} from '@contracts/index';
import {
  ChevronDown,
  ChevronRight,
  CircleAlert,
  Columns2,
  X,
} from 'lucide-react';
import {
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useMemo,
  useState,
} from 'react';
import type { Finding, FindingNote } from '@contracts/index';

import { EvidencePdfPreview } from '@/components/evidence/evidence-pdf-preview';
import { EvidenceSegment } from '@/components/workbench/evidence-segment';
import {
  CoverageSegment,
  type CoverageRollup,
} from '@/components/workbench/coverage-segment';
import { OutputsSegment } from '@/components/workbench/outputs-segment';
import { VerdictMark } from '@/components/verdict-mark';
import { addFindingNote, isDesktopRuntime, listFindingNotes } from '@/lib/ipc';
import { type WorkbenchSelection, useUiStore } from '@/store/ui-store';

interface WorkbenchPanelProps {
  messages: ThreadMessage[];
  findings?: Finding[];
  runId?: string | null;
  period?: string | null;
  artifacts: ArtifactSummary[];
  selection: WorkbenchSelection | null;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onClose: () => void;
  onArtifactsChanged: () => void;
  onDismissFinding?: (fingerprint: string, reason: string) => Promise<void>;
  blindSpots?: BlindSpot[];
  lastSyncedAt?: string | null;
  resyncing?: boolean;
  onResync?: () => void;
  onBrowseSkills?: () => void;
}

export function WorkbenchPanel({
  messages,
  findings = [],
  runId = null,
  period = null,
  artifacts,
  selection,
  onSelect,
  onClose,
  onArtifactsChanged,
  onDismissFinding,
  blindSpots = [],
  lastSyncedAt = null,
  resyncing = false,
  onResync,
  onBrowseSkills,
}: WorkbenchPanelProps) {
  const workbenchWidth = useUiStore(state => state.workbenchWidth);
  const setWorkbenchWidth = useUiStore(state => state.setWorkbenchWidth);
  const segment = useUiStore(state => state.workbenchSegment);
  const setSegment = useUiStore(state => state.setWorkbenchSegment);
  const index = useCitations()?.index;
  const cards = useMemo(
    () => index?.cards ?? aggregateCards(messages).cards,
    [index, messages],
  );
  const charts = useMemo(
    () =>
      messages.flatMap(message =>
        (message.grounding?.charts ?? []).map(chart => ({
          chart,
          messageId: message.id,
        })),
      ),
    [messages],
  );
  const coverage = useMemo(
    () => aggregateCoverage(messages, artifacts, blindSpots, lastSyncedAt),
    [artifacts, blindSpots, lastSyncedAt, messages],
  );

  useEffect(() => {
    if (selection?.kind === 'card' || selection?.kind === 'finding')
      setSegment('evidence');
    if (selection?.kind === 'artifact') setSegment('outputs');
  }, [selection, setSegment]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (document.querySelector('dialog[open]')) return;
      if (
        (event.metaKey || event.ctrlKey) &&
        ['1', '2', '3'].includes(event.key)
      ) {
        event.preventDefault();
        setSegment(
          (['evidence', 'outputs', 'coverage'] as const)[Number(event.key) - 1],
        );
      } else if (event.key === 'Escape') {
        onSelect(null);
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onSelect]);

  useEffect(() => {
    const markUserScroll = () => {
      lastUserScrollAt = performance.now();
    };
    window.addEventListener('wheel', markUserScroll, { passive: true });
    window.addEventListener('touchmove', markUserScroll, { passive: true });
    return () => {
      window.removeEventListener('wheel', markUserScroll);
      window.removeEventListener('touchmove', markUserScroll);
    };
  }, []);

  function beginResize(event: ReactPointerEvent<HTMLDivElement>) {
    event.currentTarget.setPointerCapture(event.pointerId);
    const startX = event.clientX;
    const startWidth =
      event.currentTarget.parentElement?.getBoundingClientRect().width ??
      workbenchWidth;
    const handle = event.currentTarget;
    const onMove = (moveEvent: PointerEvent) =>
      setWorkbenchWidth(startWidth + startX - moveEvent.clientX);
    const onEnd = () => {
      handle.removeEventListener('pointermove', onMove);
      handle.removeEventListener('pointerup', onEnd);
      handle.removeEventListener('pointercancel', onEnd);
    };
    handle.addEventListener('pointermove', onMove);
    handle.addEventListener('pointerup', onEnd);
    handle.addEventListener('pointercancel', onEnd);
  }

  return (
    <aside
      className="evidence-panel workbench-panel"
      aria-label="Workbench panel"
      style={{ width: workbenchWidth }}
    >
      <div
        className="workbench-resize-handle"
        role="separator"
        aria-label="Resize Workbench"
        aria-orientation="vertical"
        tabIndex={0}
        aria-valuemin={320}
        aria-valuemax={620}
        aria-valuenow={workbenchWidth}
        onDoubleClick={() => setWorkbenchWidth(468)}
        onKeyDown={event => {
          const size = {
            ArrowLeft: workbenchWidth + 16,
            ArrowRight: workbenchWidth - 16,
            Home: 320,
            End: 620,
          }[event.key];
          if (size !== undefined) {
            event.preventDefault();
            setWorkbenchWidth(size);
          }
        }}
        onPointerDown={beginResize}
      />
      <header className="workbench-heading">
        <nav className="workbench-segments" aria-label="Workbench sections">
          {(['evidence', 'outputs', 'coverage'] as const).map(item => (
            <button
              type="button"
              key={item}
              aria-pressed={segment === item}
              className={segment === item ? 'active' : undefined}
              onClick={() => setSegment(item)}
            >
              {item}
              <span>
                {item === 'evidence'
                  ? cards.length + findings.length
                  : item === 'outputs'
                    ? charts.length + artifacts.length
                    : coverage.gaps.length || ''}
              </span>
            </button>
          ))}
        </nav>
        <button
          className="icon-button"
          type="button"
          aria-label="Reset panel width"
          title="Reset panel width"
          onClick={() => setWorkbenchWidth(468)}
        >
          <Columns2 />
        </button>
        <button
          className="icon-button"
          type="button"
          aria-label="Close Workbench"
          onClick={onClose}
        >
          <X />
        </button>
      </header>
      <div className="workbench-body" key={segment}>
        {segment === 'evidence' && (
          <EvidenceSegment
            cards={cards}
            artifacts={artifacts}
            hasFindings={findings.length > 0}
            selection={selection}
            onSelect={onSelect}
            onJump={messageId => jumpToMessage(messageId)}
            findingRows={findings.map(finding => (
              <FindingRow
                key={finding.fingerprint}
                finding={finding}
                expanded={
                  selection?.kind === 'finding' &&
                  selection.fingerprint === finding.fingerprint
                }
                activeRowId={
                  selection?.kind === 'finding' &&
                  selection.fingerprint === finding.fingerprint
                    ? selection.rowId
                    : null
                }
                runId={runId}
                period={period}
                onSelect={onSelect}
                onDismiss={onDismissFinding}
              />
            ))}
          />
        )}
        {segment === 'outputs' && (
          <OutputsSegment
            charts={charts}
            artifacts={artifacts}
            selection={selection}
            onSelect={onSelect}
            onArtifactsChanged={onArtifactsChanged}
            onBrowseSkills={onBrowseSkills}
            onJump={(messageId, chartId) => jumpToMessage(messageId, chartId)}
          />
        )}
        {segment === 'coverage' && (
          <CoverageSegment
            messages={messages}
            coverage={coverage}
            resyncing={resyncing}
            onResync={onResync}
          />
        )}
      </div>
    </aside>
  );
}

function FindingRow({
  finding,
  expanded,
  activeRowId,
  runId,
  period,
  onSelect,
  onDismiss,
}: {
  finding: Finding;
  expanded: boolean;
  activeRowId: string | null;
  runId: string | null;
  period: string | null;
  onSelect: (selection: WorkbenchSelection | null) => void;
  onDismiss?: (fingerprint: string, reason: string) => Promise<void>;
}) {
  const [notes, setNotes] = useState<FindingNote[]>([]);
  const [note, setNote] = useState('');
  const [dismissalReason, setDismissalReason] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const evidenceRows = [finding.evidence.first, ...finding.evidence.rest];
  const activeRow =
    evidenceRows.find(row => row.id === activeRowId) ?? evidenceRows[0] ?? null;

  useEffect(() => {
    if (!expanded || !isDesktopRuntime()) return;
    let active = true;
    listFindingNotes(finding.fingerprint)
      .then(items => {
        if (active) setNotes(items);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorText(reason));
      });
    return () => {
      active = false;
    };
  }, [expanded, finding.fingerprint]);

  async function saveNote() {
    if (!note.trim()) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await addFindingNote(finding.fingerprint, period, note);
      setNotes(current => [...current, saved]);
      setNote('');
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  }

  async function dismiss() {
    if (!runId || !dismissalReason.trim() || !onDismiss) return;
    setSaving(true);
    setError(null);
    try {
      await onDismiss(finding.fingerprint, dismissalReason);
      setDismissalReason('');
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  }

  return (
    <article
      className={
        expanded ? 'expanded workbench-finding-row' : 'workbench-finding-row'
      }
    >
      <button
        type="button"
        className="workbench-card-row"
        aria-expanded={expanded}
        onClick={() =>
          onSelect(
            expanded
              ? null
              : {
                  kind: 'finding',
                  fingerprint: finding.fingerprint,
                  rowId: null,
                },
          )
        }
      >
        {expanded ? <ChevronDown /> : <ChevronRight />}
        <span>
          <strong>{finding.headline}</strong>
          <small>Finding · {finding.detector.replaceAll('_', ' ')}</small>
        </span>
        <em>{finding.severity}</em>
      </button>
      {expanded && (
        <div className="workbench-card-detail evidence-detail workbench-finding-detail">
          <div className="evidence-finding-heading">
            <div className="evidence-finding-status">
              <VerdictMark verdict={finding.verdict} />
              <span className={`finding-severity ${finding.severity}`}>
                <CircleAlert /> {finding.severity} severity
              </span>
            </div>
            <p>{finding.rule}</p>
          </div>
          <div className="evidence-metrics">
            {Object.entries(finding.metrics).map(([label, value]) => (
              <div key={label}>
                <span>{label.replaceAll('_', ' ')}</span>
                <strong>{value}</strong>
              </div>
            ))}
          </div>
          <div className="evidence-rows">
            {evidenceRows.map(row => (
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
                  <span>
                    As of {new Date(row.citation.recordAsOf).toLocaleString()}
                  </span>
                </footer>
              </article>
            ))}
          </div>
          {activeRow && <EvidencePdfPreview citation={activeRow.citation} />}
          <section className="finding-review" aria-label="Finding review">
            <div>
              <strong>Analyst notes</strong>
              {notes.length === 0 ? (
                <span>No notes yet.</span>
              ) : (
                notes.map(item => (
                  <article key={item.id}>
                    <p>{item.note}</p>
                    <small>
                      {item.authorId} ·{' '}
                      {new Date(item.createdAt).toLocaleString()}
                    </small>
                  </article>
                ))
              )}
              <textarea
                value={note}
                onChange={event => setNote(event.target.value)}
                placeholder="Add a period-specific note"
                maxLength={4000}
              />
              <button
                type="button"
                onClick={() => void saveNote()}
                disabled={saving || !note.trim()}
              >
                Add note
              </button>
            </div>
            <div>
              <strong>Dismiss this finding</strong>
              <span>
                It stays suppressed until the underlying evidence changes.
              </span>
              <input
                value={dismissalReason}
                onChange={event => setDismissalReason(event.target.value)}
                placeholder="Required reason"
                maxLength={1000}
              />
              <button
                className="danger-action"
                type="button"
                onClick={() => void dismiss()}
                disabled={
                  saving ||
                  !runId ||
                  !onDismiss ||
                  !dismissalReason.trim() ||
                  finding.lifecycle === 'dismissed'
                }
              >
                {finding.lifecycle === 'dismissed'
                  ? 'Dismissed'
                  : 'Dismiss finding'}
              </button>
            </div>
            {error && (
              <p className="review-error" role="alert">
                {error}
              </p>
            )}
          </section>
        </div>
      )}
    </article>
  );
}

function aggregateCoverage(
  messages: ThreadMessage[],
  artifacts: ArtifactSummary[],
  blindSpots: BlindSpot[],
  lastSyncedAt: string | null,
): CoverageRollup {
  const rollup: CoverageRollup = {
    cardsOffered: 0,
    cardsCited: 0,
    claimsAccepted: 0,
    claimsRejected: 0,
    reasons: new Map(),
    entities: [],
    periods: [],
    gaps: [],
    surveillanceGaps: [],
    staleCards: [],
  };
  const entities = new Set<string>();
  const periods = new Set<string>();
  const gaps = new Set<string>();
  for (const message of messages) {
    const grounding = message.grounding;
    if (!grounding) continue;
    rollup.cardsOffered += grounding.coverage.cardsOffered;
    rollup.cardsCited += grounding.coverage.cardsCited;
    rollup.claimsAccepted += grounding.coverage.claimsAccepted;
    rollup.claimsRejected += grounding.coverage.claimsRejected;
    for (const gap of grounding.unsupported) gaps.add(gap);
    for (const reason of grounding.coverage.rejectionReasons) {
      rollup.reasons.set(reason, (rollup.reasons.get(reason) ?? 0) + 1);
    }
    for (const card of grounding.cards) {
      if (card.seriesKey) {
        entities.add(card.seriesKey.entityName);
        periods.add(card.seriesKey.period);
      }
    }
  }
  rollup.entities = [...entities].sort();
  rollup.periods = [...periods].sort();
  for (const artifact of artifacts) {
    for (const gap of artifact.gaps) gaps.add(`${gap.key}: ${gap.reason}`);
  }
  rollup.gaps = [...gaps].sort();
  rollup.surveillanceGaps = [
    ...new Set(
      blindSpots.map(spot => {
        const affected =
          spot.affected_entities.length > 0
            ? ` (${spot.affected_entities.join(', ')})`
            : '';
        return `${spot.detector}: ${spot.reason}${affected}`;
      }),
    ),
  ].sort();
  const syncTime = lastSyncedAt ? Date.parse(lastSyncedAt) : Number.NaN;
  if (Number.isFinite(syncTime)) {
    const stale = new Map<
      string,
      { id: string; label: string; asOf: string }
    >();
    for (const message of messages) {
      for (const card of message.grounding?.cards ?? []) {
        if (
          Date.parse(card.asOf) < syncTime &&
          !stale.has(cardIdentity(card))
        ) {
          stale.set(cardIdentity(card), {
            id: card.id,
            label: card.label,
            asOf: card.asOf,
          });
        }
      }
    }
    rollup.staleCards = [...stale.values()].sort((left, right) =>
      left.asOf.localeCompare(right.asOf),
    );
  }
  return rollup;
}

function errorText(reason: unknown) {
  return reason instanceof Error ? reason.message : String(reason);
}

let lastUserScrollAt = 0;

function jumpToMessage(messageId: string, chartId?: string) {
  const target = chartId
    ? document.querySelector(`[data-chart-id="${CSS.escape(chartId)}"]`)
    : document.querySelector(`[data-message-id="${CSS.escape(messageId)}"]`);
  const recentlyScrolled = performance.now() - lastUserScrollAt < 300;
  target?.scrollIntoView({
    block: 'center',
    behavior: recentlyScrolled ? 'auto' : 'smooth',
  });
  target?.classList.add('thread-jump-highlight');
  window.setTimeout(
    () => target?.classList.remove('thread-jump-highlight'),
    1_200,
  );
}
