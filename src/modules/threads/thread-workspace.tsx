import { Workflow as WorkflowIcon } from 'lucide-react';
import { startWorkflow } from '@/modules/workflows/model';
import type { OpenDocument } from '@/modules/library/reader-target';
import { MaterialScope } from './materials';
import { ThreadSourceAccess } from './source-access';
import { CitationScope, aggregateCards } from './citations';
import { TopBar } from '@/app/top-bar';
import { Button, IconButton } from '@/ui';
import { NotebookPen } from 'lucide-react';
import {
  BookOpenCheck,
  Check,
  Command,
  Download,
  FileCheck2,
  FileSearch,
  PanelRight,
  Pin,
  RotateCcw,
  Sparkles,
  WifiOff,
  X,
} from 'lucide-react';
import { type ReactNode, useMemo, useState } from 'react';
import { desktop } from '@/lib/ipc';
import { save } from '@tauri-apps/plugin-dialog';
import type {
  ArtifactSummary,
  CatalogueSearchHit,
  CoverageCard as CoverageCardModel,
  DatasetAnswer,
  DatasetFetchOutcome,
  EdgeReviewOutcome,
  Finding,
  FetchReport,
  ModelEdgeReview,
  PersistedRun,
  PinnedViewRefresh,
  PromptViewPlan,
  PromotedView,
  SkillManifest,
  TerminalBlock,
  ThreadKind,
  ThreadMessage,
  ThreadSummary,
} from '@contracts/index';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { CoverageCard } from '@/components/answers/coverage-card';
import { DatasetAnswerCard } from '@/components/answers/dataset-answer-card';
import { Composer as ThreadComposer } from '@/components/threads/composer';
import { createThreadDrafts } from '@/components/threads/use-thread-draft';
import { MessageList } from '@/components/threads/message-list';
import { EmptyThreadSuggestions } from '@/components/skills/empty-thread-suggestions';
import { WorkbenchPanel } from '@/components/workbench/workbench-panel';
import {
  exportDatasetAppendix,
  pinDataset,
  suggestDatasetMapping,
} from '@/lib/ipc';
import { blindSpotsFromRun } from '@/lib/run';
import { type EvidenceSelection } from '@/store/ui-store';
import { Stepper, type StepperItem } from '@/ui';
import { FindingsList } from '@/modules/threads/findings-list';
import {
  TerminalHistory,
  PinnedViewCard,
} from '@/modules/threads/terminal-history';

export type CatalogueRouteView =
  | { kind: 'coverage'; card: CoverageCardModel }
  | {
      kind: 'dataset';
      hit: CatalogueSearchHit;
      answer: DatasetAnswer | null;
      outcome: DatasetFetchOutcome | null;
    }
  | { kind: 'choice'; hits: CatalogueSearchHit[] };

export function ThreadWorkspace({
  thread,
  workspaceNotices,
  sample = false,
  onSearchFilings,
  onOpenCall,
  onOpenDocument,
  onActivity,
  onCreateReport,
  notices,
  modelReady,
  run,
  findings,
  blocks,
  messages,
  catalogueRoute,
  fetchReports,
  artifacts,
  responding,
  progressDetail,
  pendingReceipts,
  conversationWarnings,
  paintDurations,
  pinnedRefresh,
  promotedViews,
  modelEdgeReviews,
  promptViewPlan,
  evidenceOpen,
  onToggleEvidence,
  onPreflight,
  onDetect,
  onReplay,
  preflightRunning,
  detectionRunning,
  replayRunning,
  onBrowseSkills,
  onRunSkill,
  onSelectCatalogue,
  onFetchCatalogue,
  onExploreCatalogue,
  onPin,
  onComposerEntry,
  onCancelConversation,
  onRetryMessage,
  onPinBlock,
  onPromoteBlock,
  onReviewModelEdge,
  onExport,
  exportRunning,
  promotingBlockId,
  reviewingEdgeKey,
  exportNotice,
  evidenceSelection,
  onSelectEvidence,
  onArtifactsChanged,
  onDismissFinding,
}: {
  thread: ThreadSummary;
  workspaceNotices?: ReactNode;
  sample?: boolean;
  onActivity: () => void;
  onSearchFilings?: () => void;
  onOpenCall?: (id: string) => void;
  onOpenDocument?: OpenDocument;
  onCreateReport: () => void;
  notices: number;
  modelReady: boolean;
  run: PersistedRun | null;
  findings: Finding[];
  blocks: TerminalBlock[];
  messages: ThreadMessage[];
  catalogueRoute: CatalogueRouteView | null;
  fetchReports: Record<string, FetchReport>;
  artifacts: ArtifactSummary[];
  responding: boolean;
  progressDetail: string | null;
  pendingReceipts?: FetchReport['receipts'];
  conversationWarnings: Record<string, string>;
  paintDurations: Record<string, number>;
  pinnedRefresh: PinnedViewRefresh | null;
  promotedViews: PromotedView[];
  modelEdgeReviews: ModelEdgeReview[];
  promptViewPlan: PromptViewPlan | null;
  evidenceOpen: boolean;
  onToggleEvidence: () => void;
  onPreflight: () => void;
  onDetect: () => void;
  onReplay: () => void;
  preflightRunning: boolean;
  detectionRunning: boolean;
  replayRunning: boolean;
  onBrowseSkills: () => void;
  onRunSkill: (skill: SkillManifest) => void;
  onSelectCatalogue: (hit: CatalogueSearchHit) => void;
  onFetchCatalogue: (hit: CatalogueSearchHit) => void;
  onExploreCatalogue: () => void;
  onPin: () => void;
  onComposerEntry: (
    input: string,
    enteredAt: number,
    deepResearch: boolean,
  ) => Promise<void>;
  onCancelConversation: () => void;
  onRetryMessage: (message: ThreadMessage) => void;
  onPinBlock: (blockId: string) => void;
  onPromoteBlock: (blockId: string) => void;
  onReviewModelEdge: (reviewKey: string, outcome: EdgeReviewOutcome) => void;
  onExport: () => void;
  exportRunning: boolean;
  promotingBlockId: string | null;
  reviewingEdgeKey: string | null;
  exportNotice: string | null;
  evidenceSelection: EvidenceSelection | null;
  onSelectEvidence: (selection: EvidenceSelection | null) => void;
  onArtifactsChanged: () => void;
  onDismissFinding: (fingerprint: string, reason: string) => Promise<void>;
}) {
  const [drafts] = useState(createThreadDrafts);
  const [bundleBusy, setBundleBusy] = useState(false);
  const [bundleResult, setBundleResult] = useState<{
    id: string;
    note: string;
    failed?: boolean;
  }>();
  const canExport = messages.some(m => m.grounding?.claims.length);
  async function exportThread() {
    if (bundleBusy || responding || !canExport) return;
    setBundleBusy(true);
    setBundleResult(undefined);
    try {
      const path = await desktop<string | null>('export_thread_bundle', {
        threadId: thread.id,
      });
      if (path)
        setBundleResult({
          id: thread.id,
          note: 'Evidence bundle saved to ' + path,
        });
    } catch (error) {
      setBundleResult({ id: thread.id, note: String(error), failed: true });
    } finally {
      setBundleBusy(false);
    }
  }
  const blindSpots = blindSpotsFromRun(run);
  const suggestedFollowUp = useMemo(
    () =>
      [...messages].reverse().find(message => message.role === 'assistant')
        ?.followUps[0] ?? null,
    [messages],
  );
  const reviewed = run?.steps.some(
    step => step.kind === 'review' && step.status === 'completed',
  );
  const runStepsWithFollowUps =
    run?.steps.filter(step => step.followUps.length > 0) ?? [];
  const latestRunStepId = runStepsWithFollowUps.at(-1)?.id ?? null;
  const citations = useMemo(() => aggregateCards(messages), [messages]);
  const workbenchCounts = messages.reduce(
    (counts, message) => {
      if (!message.grounding) return counts;
      counts.outputs += message.grounding.charts.length;
      counts.gaps += message.grounding.unsupported.length;
      return counts;
    },
    { outputs: 0, gaps: 0 },
  );
  workbenchCounts.outputs += artifacts.length;
  workbenchCounts.gaps +=
    artifacts.reduce((total, artifact) => total + artifact.gaps.length, 0) +
    blindSpots.length;
  const surveillanceSteps: StepperItem[] = [
    {
      id: 'preflight',
      label: 'Preflight',
      status: preflightRunning ? 'running' : run ? 'completed' : 'idle',
      detail: run ? `${blindSpots.length} blind spots` : undefined,
    },
    {
      id: 'detect',
      label: 'Detect',
      status: detectionRunning
        ? 'running'
        : run?.steps.some(
              step => step.kind === 'detect' && step.status === 'completed',
            )
          ? 'completed'
          : 'idle',
    },
    {
      id: 'review',
      label: 'Review',
      status: run?.steps.some(
        step => step.kind === 'review' && step.status === 'completed',
      )
        ? 'completed'
        : 'idle',
      detail: findings.length > 0 ? `${findings.length} findings` : undefined,
    },
    {
      id: 'export',
      label: 'Export',
      status: exportRunning
        ? 'running'
        : run?.steps.some(
              step => step.kind === 'export' && step.status === 'completed',
            )
          ? 'completed'
          : 'idle',
    },
  ];
  return (
    <div className="thread-workspace">
      <ThreadSourceAccess
        key={thread.id}
        threadId={thread.id}
        sample={sample}
      />
      <TopBar
        title={thread.title}
        meta={[kindLabel(thread.kind), thread.period]
          .filter(Boolean)
          .join(' · ')}
        onActivity={onActivity}
        notices={notices}
        titleMenu={
          <>
            <Button variant="ghost" onClick={onPin}>
              <Pin />
              {thread.pinned ? 'Unpin thread' : 'Pin thread'}
            </Button>
            <Button variant="ghost" onClick={() => startWorkflow(thread.title)}>
              <WorkflowIcon />
              Make this a workflow
            </Button>
            {reviewed && (
              <Button
                variant="ghost"
                onClick={onExport}
                disabled={exportRunning}
              >
                <Download />
                {exportRunning ? 'Exporting…' : 'Export report'}
              </Button>
            )}
          </>
        }
      >
        {pinnedRefresh?.stale && (
          <span className="pinned-view-label stale">
            <RotateCcw /> Older manifest
          </span>
        )}
        <Button onClick={onCreateReport}>
          <NotebookPen />
          Create report
        </Button>
        <Button
          onClick={() => void exportThread()}
          disabled={!canExport || responding || bundleBusy}
          title={
            canExport
              ? 'Save verified claims, cited source records and a receipt'
              : 'A verified claim is needed to export a bundle'
          }
        >
          <Download />
          {bundleBusy ? 'Exporting…' : 'Export bundle'}
        </Button>
        {!evidenceOpen && (
          <IconButton
            label={
              'Open workbench · ' +
              citations.cards.length +
              ' sources · ' +
              workbenchCounts.outputs +
              ' outputs · ' +
              workbenchCounts.gaps +
              ' gaps'
            }
            onClick={onToggleEvidence}
          >
            <PanelRight />
          </IconButton>
        )}
      </TopBar>
      {workspaceNotices}
      {thread.kind === 'surveillance' && (
        <div className="surveillance-strip">
          <Stepper
            items={surveillanceSteps}
            onStep={step => {
              if (step === 'preflight') onPreflight();
              else if (step === 'detect' || step === 'review') onDetect();
              else if (step === 'export') onExport();
            }}
          />
          {thread.pinned && (
            <button
              className="quiet-button"
              type="button"
              disabled={replayRunning}
              onClick={onReplay}
            >
              <RotateCcw />
              {replayRunning ? 'Replaying…' : 'Replay pinned'}
            </button>
          )}
        </div>
      )}

      {runStepsWithFollowUps.map(step => (
        <section
          className="run-step-next-steps"
          key={step.id}
          aria-label={`${step.kind.replaceAll('_', ' ')} next steps`}
        >
          <small>
            {step.kind.replaceAll('_', ' ')} · {step.status}
          </small>
          <FollowUpBar
            threadId={thread.id}
            anchorId={step.id}
            followUps={step.followUps}
            latest={step.id === latestRunStepId}
          />
        </section>
      ))}

      <MaterialScope
        searchFilings={onSearchFilings}
        openCall={onOpenCall}
        openDocument={onOpenDocument}
        key={thread.id}
        threadId={thread.id}
        messages={messages}
        responding={responding}
      >
        <CitationScope index={citations}>
          <div
            className={
              evidenceOpen
                ? 'workspace-grid evidence-visible'
                : 'workspace-grid'
            }
          >
            <section className="workspace-content">
              <div className="artifact-stack">
                {catalogueRoute && (
                  <CatalogueRoutePanel
                    view={catalogueRoute}
                    onSelect={onSelectCatalogue}
                    onFetch={onFetchCatalogue}
                    onExplore={onExploreCatalogue}
                  />
                )}
                {messages.length === 0 && !responding && !catalogueRoute && (
                  <EmptyThreadSuggestions
                    kind={thread.kind}
                    onRun={onRunSkill}
                  />
                )}
                {(messages.length > 0 || responding) && (
                  <MessageList
                    modelReady={modelReady}
                    messages={messages}
                    fetchReports={fetchReports}
                    artifacts={artifacts}
                    responding={responding}
                    progressDetail={progressDetail}
                    pendingReceipts={pendingReceipts}
                    warnings={conversationWarnings}
                    onRetry={onRetryMessage}
                    onEvidence={cardId =>
                      onSelectEvidence({ kind: 'card', cardId, compact: true })
                    }
                    onArtifact={artifactId => {
                      onSelectEvidence({
                        kind: 'artifact',
                        artifactId,
                        view: 'preview',
                      });
                      if (!evidenceOpen) onToggleEvidence();
                    }}
                    onArtifactsChanged={onArtifactsChanged}
                  />
                )}
                {bundleResult?.id === thread.id && (
                  <div
                    className="export-notice"
                    role={bundleResult.failed ? 'alert' : 'status'}
                  >
                    {!bundleResult.failed && <FileCheck2 />}
                    <span>{bundleResult.note}</span>
                    <IconButton
                      label="Dismiss"
                      onClick={() => setBundleResult(undefined)}
                    >
                      <X />
                    </IconButton>
                  </div>
                )}
                {exportNotice && (
                  <div className="export-notice" role="status">
                    <FileCheck2 /> <span>{exportNotice}</span>
                  </div>
                )}
                {modelEdgeReviews.length > 0 && (
                  <ModelEdgeReviewQueue
                    reviews={modelEdgeReviews}
                    reviewingKey={reviewingEdgeKey}
                    onReview={onReviewModelEdge}
                  />
                )}
                {promptViewPlan && !promptViewPlan.block && (
                  <PromptViewPlanCard plan={promptViewPlan} />
                )}
                {run?.steps.some(
                  step => step.kind === 'detect' && step.status === 'completed',
                ) && (
                  <FindingsList
                    findings={findings}
                    blindSpots={blindSpots}
                    selectedFingerprint={
                      evidenceSelection?.kind === 'finding'
                        ? evidenceSelection.fingerprint
                        : null
                    }
                    onSelect={findingFingerprint =>
                      onSelectEvidence(
                        findingFingerprint
                          ? {
                              kind: 'finding',
                              fingerprint: findingFingerprint,
                              rowId: null,
                            }
                          : null,
                      )
                    }
                  />
                )}
                {pinnedRefresh && <PinnedViewCard refresh={pinnedRefresh} />}
                {blocks.length > 0 && (
                  <TerminalHistory
                    threadId={thread.id}
                    blocks={blocks}
                    paintDurations={paintDurations}
                    onPin={onPinBlock}
                    onPromote={onPromoteBlock}
                    promotedViews={promotedViews}
                    promotingBlockId={promotingBlockId}
                  />
                )}
              </div>
              <ThreadComposer
                drafts={drafts}
                thread={thread}
                onEntry={onComposerEntry}
                responding={responding}
                onCancel={onCancelConversation}
                suggestedFollowUp={suggestedFollowUp}
                contextKey={messages.at(-1)?.id ?? null}
              />
            </section>
            {evidenceOpen && (
              <WorkbenchPanel
                messages={messages}
                findings={findings}
                runId={run?.id ?? null}
                period={thread.period}
                artifacts={artifacts}
                selection={evidenceSelection}
                onSelect={onSelectEvidence}
                onClose={onToggleEvidence}
                onArtifactsChanged={onArtifactsChanged}
                onDismissFinding={onDismissFinding}
                blindSpots={blindSpots}
                lastSyncedAt={run?.fingerprint.backend_as_of ?? null}
                onBrowseSkills={onBrowseSkills}
              />
            )}
          </div>
        </CitationScope>
      </MaterialScope>
    </div>
  );
}

function ModelEdgeReviewQueue({
  reviews,
  reviewingKey,
  onReview,
}: {
  reviews: ModelEdgeReview[];
  reviewingKey: string | null;
  onReview: (reviewKey: string, outcome: EdgeReviewOutcome) => void;
}) {
  return (
    <section
      className="panel model-edge-review-panel"
      aria-labelledby="model-edge-review-title"
    >
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Relationship review</span>
          <h2 id="model-edge-review-title">
            {reviews.length} model-extracted{' '}
            {reviews.length === 1 ? 'edge' : 'edges'} need review
          </h2>
        </div>
        <span className="phase-pill">
          <BookOpenCheck /> Verbatim required
        </span>
      </div>
      <div className="model-edge-review-list">
        {reviews.map(review => {
          const busy = reviewingKey === review.reviewKey;
          return (
            <article key={review.reviewKey}>
              <div className="model-edge-review-heading">
                <div>
                  <strong>
                    {review.sourceName} → {review.targetName}
                  </strong>
                  <span>
                    {review.kind.replaceAll('_', ' ')}
                    {review.period ? ` · ${review.period}` : ''}
                    {review.value
                      ? ` · ${review.value}${review.unit ? ` ${review.unit}` : ''}`
                      : ''}
                  </span>
                </div>
                <small>
                  {Math.round(review.confidence * 100)}% extraction confidence
                </small>
              </div>
              <blockquote>{review.verbatim}</blockquote>
              <div className="model-edge-review-footer">
                <span>
                  <FileSearch /> {review.citation.documentId} · page{' '}
                  {review.citation.page} · {review.citation.backendRecordId}
                </span>
                <div>
                  <button
                    type="button"
                    className="edge-reject-button"
                    disabled={busy}
                    onClick={() => onReview(review.reviewKey, 'rejected')}
                  >
                    <X /> Reject
                  </button>
                  <button
                    type="button"
                    className="edge-confirm-button"
                    disabled={busy}
                    onClick={() => onReview(review.reviewKey, 'confirmed')}
                  >
                    <Check /> {busy ? 'Saving…' : 'Confirm edge'}
                  </button>
                </div>
              </div>
            </article>
          );
        })}
      </div>
    </section>
  );
}

function PromptViewPlanCard({ plan }: { plan: PromptViewPlan }) {
  return (
    <div className="thread-message assistant" role="status">
      <span className="thread-message-mark">
        <Sparkles />
      </span>
      <div>
        <p>{plan.explanation}</p>
        {plan.suggestedAlternative && (
          <small>{plan.suggestedAlternative}</small>
        )}
      </div>
    </div>
  );
}

export function kindLabel(kind: ThreadKind) {
  return {
    surveillance: 'Surveillance thread',
    terminal: 'Command thread',
    view: 'Exploratory view',
    review: 'Review thread',
  }[kind];
}

function CatalogueRoutePanel({
  view,
  onSelect,
  onFetch,
  onExplore,
}: {
  view: CatalogueRouteView;
  onSelect: (hit: CatalogueSearchHit) => void;
  onFetch: (hit: CatalogueSearchHit) => void;
  onExplore: () => void;
}) {
  if (view.kind === 'coverage') {
    return (
      <CoverageCard
        card={view.card}
        onDataset={onSelect}
        onFetch={onFetch}
        onOpenGroup={onExplore}
        onChartable={onExplore}
      />
    );
  }
  if (view.kind === 'choice') {
    return (
      <article className="catalogue-choice-card">
        <span className="eyebrow">Choose a dataset</span>
        <h3>Several official datasets match</h3>
        <p>
          Choose by publisher, cadence, and update date. No model is needed.
        </p>
        <div>
          {view.hits.map(hit => (
            <button
              type="button"
              key={hit.dataset.datasetId}
              onClick={() => onSelect(hit)}
            >
              <span>
                <strong>
                  {hit.dataset.titleEn ??
                    hit.dataset.titleAr ??
                    hit.dataset.nativeId}
                </strong>
                <small>
                  {hit.publisherChain} · {hit.dataset.frequency} ·{' '}
                  {hit.dataset.updatedAt
                    ? `updated ${hit.dataset.updatedAt}`
                    : 'update not stated'}
                </small>
              </span>
              <span className={`coverage-level ${hit.dataset.level}`}>
                {hit.dataset.level.toUpperCase()}
              </span>
            </button>
          ))}
        </div>
        <button type="button" className="quiet-button" onClick={onExplore}>
          Explore all Saudi data
        </button>
      </article>
    );
  }
  if (view.answer) {
    return (
      <DatasetAnswerCard
        answer={view.answer}
        onAddToReport={() => void saveDatasetAppendix(view.answer!)}
        onPinRefresh={() =>
          void pinDataset(view.answer!.dataset.datasetId).then(() =>
            onFetch(view.hit),
          )
        }
        onSuggestMapping={() =>
          void suggestDatasetMapping(view.answer!.dataset.datasetId)
        }
      />
    );
  }
  const dataset = view.hit.dataset;
  return (
    <article className="dataset-available-card" dir="auto">
      <header>
        <div>
          <span className="eyebrow">Official dataset available</span>
          <h3>{dataset.titleEn ?? dataset.titleAr ?? dataset.nativeId}</h3>
          <p>{view.hit.publisherChain}</p>
        </div>
        <span className={`coverage-level ${dataset.level}`}>
          {dataset.access === 'import_only' ? 'Import only' : 'Available'}
        </span>
      </header>
      <dl>
        <div>
          <dt>Frequency</dt>
          <dd>{dataset.frequency}</dd>
        </div>
        <div>
          <dt>Updated</dt>
          <dd>{dataset.updatedAt ?? 'Not stated'}</dd>
        </div>
        <div>
          <dt>Licence</dt>
          <dd>{dataset.licence ?? 'Not stated'}</dd>
        </div>
      </dl>
      {view.outcome?.state === 'blocked' && (
        <div className="catalogue-blocked">
          <WifiOff />
          <div>
            <strong>{view.outcome.reason.replaceAll('_', ' ')}</strong>
            <p>{view.outcome.importHint.message}</p>
          </div>
        </div>
      )}
      {view.outcome?.state === 'needsChoice' && (
        <p>
          {view.outcome.resources.length} downloadable resources are available.
          Open Explore to choose one.
        </p>
      )}
      {view.outcome?.state === 'notTabular' && (
        <p>
          {view.outcome.libraryDocumentId
            ? 'This PDF is now searchable in the document library.'
            : 'This official resource is not a tabular dataset.'}
        </p>
      )}
      <footer>
        {view.outcome?.state !== 'notTabular' && (
          <button
            type="button"
            className="primary-button"
            onClick={() => onFetch(view.hit)}
          >
            <Download /> Fetch dataset
          </button>
        )}
        <button type="button" className="quiet-button" onClick={onExplore}>
          {view.outcome?.state === 'notTabular'
            ? 'Open Data Library'
            : dataset.access === 'import_only' ||
                view.outcome?.state === 'blocked'
              ? 'Import a file'
              : 'Open in Explore'}
        </button>
      </footer>
    </article>
  );
}

async function saveDatasetAppendix(answer: DatasetAnswer) {
  const fileName =
    answer.dataset.nativeId
      .replace(/[^\p{L}\p{N}._-]+/gu, '-')
      .replace(/^-+|-+$/g, '') || 'dataset';
  const path = await save({
    defaultPath: `${fileName}-data-appendix.json`,
    filters: [{ name: 'Data appendix', extensions: ['json'] }],
  });
  if (path) await exportDatasetAppendix(answer.dataset.datasetId, path);
}
