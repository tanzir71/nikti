import { FileCheck2, PanelRight, Pin, RotateCcw } from 'lucide-react';
import type { EdgeReviewOutcome, Finding, ModelEdgeReview, PersistedRun, PinnedViewRefresh, PromptViewPlan, PromotedView, TerminalBlock, ThreadSummary } from '@contracts/index';
import { type CommandPreview } from '@/lib/commands';
import { blindSpotsFromRun, preflightFromRun } from '@/lib/run';
import { type EvidenceSelection } from '@/store/ui-store';
import { CoverageCard } from '@/features/preflight/coverage-card';
import { PreflightCard } from '@/features/preflight/preflight-card';
import { ModelEdgeReviewQueue } from '@/features/evidence/model-edge-review-queue';
import { PromptViewPlanCard } from '@/features/terminal/prompt-view-plan-card';
import { ActivityStream } from '@/features/runs/activity-stream';
import { FindingsList } from '@/features/findings/findings-list';
import { TerminalHistory } from '@/features/terminal/terminal-history';
import { PinnedViewCard } from '@/features/terminal/pinned-view-card';
import { Composer } from '@/features/terminal/composer';
import { DatasetImport } from '@/features/terminal/dataset-import';
import { EvidencePanel } from '@/features/evidence/evidence-panel';
import { kindLabel } from '@/features/threads/utils';
import type { ReadinessAction } from '@/features/readiness/readiness-checklist';
import { IntegrityWorkbench } from '@/features/integrity/integrity-workbench';

export function ThreadWorkspace({
  onReadinessAction,
  thread,
  run,
  findings,
  blocks,
  paintDurations,
  pinnedRefresh,
  promotedViews,
  modelEdgeReviews,
  promptViewPlan,
  evidenceOpen,
  onToggleEvidence,
  onPin,
  onComposerEntry,
  onPinBlock,
  onPromoteBlock,
  onReviewModelEdge,
  onRunPreflight,
  onSync,
  onRunDetection,
  onReplayPinned,
  onExport,
  preflightRunning,
  syncRunning,
  syncNotice,
  detectionRunning,
  replayRunning,
  exportRunning,
  promotingBlockId,
  reviewingEdgeKey,
  exportNotice,
  evidenceSelection,
  onSelectEvidence,
  onDismissFinding,
}: {
  thread: ThreadSummary;
  onReadinessAction: (action: ReadinessAction) => void;
  run: PersistedRun | null;
  findings: Finding[];
  blocks: TerminalBlock[];
  paintDurations: Record<string, number>;
  pinnedRefresh: PinnedViewRefresh | null;
  promotedViews: PromotedView[];
  modelEdgeReviews: ModelEdgeReview[];
  promptViewPlan: PromptViewPlan | null;
  evidenceOpen: boolean;
  onToggleEvidence: () => void;
  onPin: () => void;
  onComposerEntry: (
    input: string,
    preview: CommandPreview,
    enteredAt: number,
  ) => Promise<void>;
  onPinBlock: (blockId: string) => void;
  onPromoteBlock: (blockId: string) => void;
  onReviewModelEdge: (reviewKey: string, outcome: EdgeReviewOutcome) => void;
  onRunPreflight: () => void;
  onSync: () => void;
  onRunDetection: () => void;
  onReplayPinned: () => void;
  onExport: () => void;
  preflightRunning: boolean;
  syncRunning: boolean;
  syncNotice: string | null;
  detectionRunning: boolean;
  replayRunning: boolean;
  exportRunning: boolean;
  promotingBlockId: string | null;
  reviewingEdgeKey: string | null;
  exportNotice: string | null;
  evidenceSelection: EvidenceSelection | null;
  onSelectEvidence: (selection: EvidenceSelection | null) => void;
  onDismissFinding: (fingerprint: string, reason: string) => Promise<void>;
}) {
  const preflight = preflightFromRun(run);
  const blindSpots = blindSpotsFromRun(run);
  const selectedFindingFingerprint = evidenceSelection?.kind === 'finding'
    ? evidenceSelection.fingerprint
    : null;
  const selectedFinding =
    findings.find(
      (finding) => finding.fingerprint === selectedFindingFingerprint,
    ) ?? null;
  const reviewed = run?.steps.some(
    (step) => step.kind === 'review' && step.status === 'completed',
  );
  return (
    <div className="thread-workspace">
      <header className="thread-header">
        <div>
          <div className="thread-title-line">
            <h1>{thread.title}</h1>
            {pinnedRefresh ? (
              <span
                className={
                  pinnedRefresh.stale ? 'pinned-view-label stale' : 'pinned-view-label'
                }
              >
                <RotateCcw /> {pinnedRefresh.stale ? 'Older manifest' : 'Pinned exploratory'}
              </span>
            ) : (
              <span className="exploratory-label">Exploratory</span>
            )}
          </div>
          <p>
            {thread.scope}
            {thread.period ? ` · ${thread.period}` : ''} · {kindLabel(thread.kind)}
          </p>
        </div>
        <div className="thread-header-actions">
          {reviewed && (
            <button
              className="quiet-button"
              type="button"
              onClick={onExport}
              disabled={exportRunning}
            >
              <FileCheck2 /> {exportRunning ? 'Exporting…' : 'Export report'}
            </button>
          )}
          <button
            className={evidenceOpen ? 'quiet-button active' : 'quiet-button'}
            type="button"
            onClick={onToggleEvidence}
          >
            <PanelRight /> Evidence
          </button>
          <button className="icon-button" type="button" aria-label="Pin thread" onClick={onPin}>
            <Pin className={thread.pinned ? 'filled' : ''} />
          </button>
        </div>
      </header>

      <div className={evidenceOpen ? 'workspace-grid evidence-visible' : 'workspace-grid'}>
        <section className="workspace-content">
          <div className="artifact-stack">
            {exportNotice && (
              <div className="export-notice" role="status">
                <FileCheck2 /> <span>{exportNotice}</span>
              </div>
            )}
            <CoverageCard preflight={preflight} />
            <IntegrityWorkbench key={thread.id} scope={thread.scope} />
            <PreflightCard
              thread={thread}
              preflight={preflight}
              run={run}
              onRunPreflight={onRunPreflight}
              onSync={onSync}
              onRunDetection={onRunDetection}
              onReplayPinned={onReplayPinned}
              preflightRunning={preflightRunning}
              syncRunning={syncRunning}
              syncNotice={syncNotice}
              detectionRunning={detectionRunning}
              replayRunning={replayRunning}
            />
            {modelEdgeReviews.length > 0 && (
              <ModelEdgeReviewQueue
                reviews={modelEdgeReviews}
                reviewingKey={reviewingEdgeKey}
                onReview={onReviewModelEdge}
              />
            )}
            {promptViewPlan && <PromptViewPlanCard plan={promptViewPlan} />}
            <ActivityStream run={run} />
            {run?.steps.some((step) => step.kind === 'detect' && step.status === 'completed') && (
              <FindingsList
                findings={findings}
                blindSpots={blindSpots}
                selectedFingerprint={selectedFindingFingerprint}
                onSelect={(findingFingerprint) =>
                  onSelectEvidence(
                    findingFingerprint
                      ? { kind: 'finding', fingerprint: findingFingerprint, rowId: null }
                      : null,
                  )
                }
              />
            )}
            {pinnedRefresh && <PinnedViewCard refresh={pinnedRefresh} onReadinessAction={onReadinessAction} />}
            {blocks.length > 0 && (
              <TerminalHistory
                threadId={thread.id}
                onReadinessAction={onReadinessAction}
                blocks={blocks}
                paintDurations={paintDurations}
                onPin={onPinBlock}
                onPromote={onPromoteBlock}
                promotedViews={promotedViews}
                promotingBlockId={promotingBlockId}
              />
            )}
          </div>
          <DatasetImport thread={thread} onEntry={onComposerEntry} />
          <Composer thread={thread} onEntry={onComposerEntry} />
        </section>
        {evidenceOpen && (
          <EvidencePanel
            finding={selectedFinding}
            selection={evidenceSelection}
            runId={run?.id ?? null}
            period={thread.period}
            onDismiss={onDismissFinding}
            onSelect={onSelectEvidence}
            onClose={onToggleEvidence}
          />
        )}
      </div>
    </div>
  );
}
