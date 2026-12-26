import { PRODUCT_NAME, appEvent } from '@/brand';
import {
  Activity,
  ArrowRight,
  BookOpenCheck,
  Boxes,
  Check,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleDashed,
  Command,
  Copy,
  Database,
  Download,
  FileCheck2,
  FileSpreadsheet,
  FileSearch,
  FileText,
  GitBranch,
  Globe2,
  HelpCircle,
  Keyboard,
  ListFilter,
  Mail,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRight,
  Paperclip,
  Pin,
  PinOff,
  Plus,
  RotateCcw,
  Search,
  Send,
  Square,
  Settings2,
  ShieldCheck,
  Sparkles,
  Trash2,
  Upload,
  WifiOff,
  X,
} from 'lucide-react';
import {
  type ClipboardEvent as ReactClipboardEvent,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { save } from '@tauri-apps/plugin-dialog';

import appLogo from '../../../src-tauri/icon-source.svg';

import type {
  ActionOutcome,
  Artifact,
  ArtifactSummary,
  BlindSpot,
  CatalogueSearchHit,
  CatalogueDataset,
  Citation,
  CoverageCard as CoverageCardModel,
  DatasetAnswer,
  DatasetFetchOutcome,
  EdgeReviewOutcome,
  EgressSummary,
  Finding,
  FindingNote,
  FetchReport,
  FollowUpAction,
  ImportedPdf,
  ImportedWorkbook,
  InferenceStatus,
  NewThreadInput,
  ModelEdgeReview,
  PersistedRun,
  PinnedViewRefresh,
  PreflightSummary,
  PromptViewPlan,
  PromotedView,
  ResearchCompany,
  ReindexStatus,
  Readiness,
  SourceOverview,
  SkillManifest,
  SkillPlan,
  Surface,
  TerminalBlock,
  ThreadKind,
  ThreadMessage,
  ThreadSummary,
  WorkbookEntity,
  WorkspaceState,
} from '@contracts/index';

import { ReindexStrip } from '@/components/reindex-strip';
import { InferenceStrip } from '@/components/inference-strip';
import { VerdictMark } from '@/components/verdict-mark';
import { LlmConfigurationDialog } from '@/components/dialogs/llm-configuration-dialog';
import { IdeasSettingsDialog } from '@/components/dialogs/ideas-settings-dialog';
import { CommandPalette } from '@/components/palette/command-palette';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { AssistantMessage } from '@/components/threads/assistant-message';
import { CoverageCard } from '@/components/answers/coverage-card';
import { DatasetAnswerCard } from '@/components/answers/dataset-answer-card';
import { CompanyMentionPicker, mentionFragment } from '@/components/threads/company-mention-picker';
import { Composer as ThreadComposer } from '@/components/threads/composer';
import { MessageList } from '@/components/threads/message-list';
import { PeerPickerDialog } from '@/components/threads/peer-picker-dialog';
import { ThreadGroup } from '@/components/threads/thread-list';
import { SkillCatalogueDialog } from '@/components/skills/skill-catalogue-dialog';
import { SkillPlanConfirmation as SkillPlanDialog } from '@/components/skills/skill-plan-confirmation';
import { CreateReportDialog, type StartReportRequest } from '@/components/documents/create-report-dialog';
import { EmptyThreadSuggestions } from '@/components/skills/empty-thread-suggestions';
import { WorkbenchPanel } from '@/components/workbench/workbench-panel';
import { ChartView } from '@/features/charts/chart-view';
import { OnboardingDialog } from '@/features/onboarding/onboarding-dialog';
import { QuickCheckReminder } from '@/features/onboarding/quick-check-reminder';
import { quickCheckIssue } from '@/features/onboarding/quick-checks';
import { useReadiness } from '@/features/readiness/readiness-provider';
import {
  createThread,
  createThreadDocumentReport,
  cancelThreadMessage,
  configureLocalInference,
  addFindingNote,
  dismissFinding,
  deleteThread,
  executeSkill,
  getEgressSummary,
  getHealth,
  getIdeaSettings,
  getWorkspaceState,
  getStartModel,
  getReadiness,
  getPublicOffline,
  getInferenceStatus,
  getInferenceConfiguration,
  getFetchReport,
  getDatasetAnswer,
  getLatestRun,
  getReindexStatus,
  importLocalPdf,
  importThreadPdf,
  importManualPortfolioEntities,
  importPastedTable,
  importPortfolioWorkbook,
  importAliasTableFile,
  isDesktopRuntime,
  listThreads,
  listTrendArticles,
  listPublicSources,
  listArtifacts,
  listSkills,
  listFindings,
  listFindingNotes,
  listModelEdgeReviews,
  listPromotedViews,
  listTerminalBlocks,
  listThreadMessages,
  routeInput,
  fetchDataset,
  exportDatasetAppendix,
  fetchOpenData,
  executeTerminalCommand,
  onInferenceStatusChanged,
  onStartModelUpdated,
  onConversationProgress,
  onConversationToken,
  onIndexProgress,
  onReindexStatusChanged,
  planSkill,
  planThreadDocument,
  planWorkspaceDocument,
  runPreflight,
  startIdeaTrendRefresh,
  runDetection,
  replayPinnedRun,
  saveReportExport,
  saveEgressLog,
  saveAliasTableFile,
  pinDataset,
  pinTerminalBlock,
  promoteTerminalBlock,
  readEvidencePdf,
  recordIdeaEvent,
  dismissStartNotice,
  resetSampleWorkspace,
  reviewModelEdge,
  refreshPinnedThread,
  refreshInferenceStatus,
  quickInferenceStatus,
  setThreadPinned,
  sendThreadMessage,
  retryThreadMessage,
  setIdeasEnabled,
  suggestDatasetMapping,
  switchWorkspace,
  type IndexProgress,
  type DocumentRequestInput,
  type InferenceConfiguration,
  type StartModel as GuidedStartModel,
  type TrendArticle,
} from '@/lib/ipc';
import { evidenceOverlayStyle, extractPdfText, renderPdfPage } from '@/lib/pdf';
import { parsePastedGrid, type PastedGrid } from '@/lib/paste';
import { blindSpotsFromRun, preflightFromRun } from '@/lib/run';
import { useUiStore, type EvidenceSelection } from '@/store/ui-store';
import { Stepper, type StepperItem } from '@/ui';
import { SourcesView } from '@/views/sources-view';

const IDLE_REINDEX: ReindexStatus = {
  state: 'idle',
  message: 'Search index is ready',
};

const DISABLED_INFERENCE: InferenceStatus = {
  state: 'disabled',
  message: 'No language model is configured. Deterministic analysis and public data remain available.',
  providerLabel: null,
  providerTier: null,
  model: null,
  egressActive: false,
  deterministicFeaturesAvailable: true,
  unavailableFeatures: ['narration', 'model-assisted extraction'],
  contextLength: null,
  plainChatAvailable: false,
  jsonSchemaAvailable: false,
  toolCallingAvailable: false,
  toolCallShape: 'broken',
  checkedAt: null,
};

type CatalogueRouteView =
  | { kind: 'coverage'; card: CoverageCardModel }
  | { kind: 'dataset'; hit: CatalogueSearchHit; answer: DatasetAnswer | null; outcome: DatasetFetchOutcome | null }
  | { kind: 'choice'; hits: CatalogueSearchHit[] };

const PRIMARY_WORKSPACE: WorkspaceState = { id: 'primary', sampleAvailable: true };

export function quickThreadTitle(prompt: string) {
  const normalized = prompt.trim().replace(/\s+/gu, ' ');
  if (normalized.length <= 72) return normalized;
  return `${normalized.slice(0, 69).trimEnd()}...`;
}

export function AppShell() {
  const [threads, setThreads] = useState<ThreadSummary[]>([]);
  const [reindex, setReindex] = useState<ReindexStatus>(IDLE_REINDEX);
  const [inference, setInference] = useState<InferenceStatus>(DISABLED_INFERENCE);
  const [inferenceNotice, setInferenceNotice] = useState<string | null>(null);
  const [egressSummary, setEgressSummary] = useState<EgressSummary | null>(null);
  const [health, setHealth] = useState('Checking native services…');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [llmDialogOpen, setLlmDialogOpen] = useState(false);
  const [ideasSettingsOpen, setIdeasSettingsOpen] = useState(false);
  const [ideasSettingsRevision, setIdeasSettingsRevision] = useState(0);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [guideDialogOpen, setGuideDialogOpen] = useState(false);
  const [guidedSurface, setGuidedSurface] = useState<Surface | null>(null);
  const [peerUnlock, setPeerUnlock] = useState<{
    threadId: string;
    entityId: string;
    action: FollowUpAction;
    label: string;
  } | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceState>(PRIMARY_WORKSPACE);
  const [workspaceSwitching, setWorkspaceSwitching] = useState(false);
  const [sourcesOpen, setSourcesOpen] = useState(false);
  const [sourceQuestionDraft, setSourceQuestionDraft] = useState<{ threadId: string; prompt: string } | null>(null);
  const [pendingSkillPlan, setPendingSkillPlan] = useState<SkillPlan | null>(null);
  const [skillExecutionBusy, setSkillExecutionBusy] = useState(false);
  const [blocks, setBlocks] = useState<Record<string, TerminalBlock[]>>({});
  const [threadMessages, setThreadMessages] = useState<Record<string, ThreadMessage[]>>({});
  const [catalogueRoutes, setCatalogueRoutes] = useState<Record<string, CatalogueRouteView | null>>({});
  const [threadArtifacts, setThreadArtifacts] = useState<Record<string, ArtifactSummary[]>>({});
  const [respondingThreads, setRespondingThreads] = useState<Record<string, boolean>>({});
  const [conversationProgress, setConversationProgress] = useState<Record<string, string>>({});
  const [conversationStreaming, setConversationStreaming] = useState<Record<string, string>>({});
  const [conversationWarnings, setConversationWarnings] = useState<Record<string, string>>({});
  const [fetchReports, setFetchReports] = useState<Record<string, FetchReport>>({});
  const [paintDurations, setPaintDurations] = useState<Record<string, number>>({});
  const [runs, setRuns] = useState<Record<string, PersistedRun | null>>({});
  const [findings, setFindings] = useState<Record<string, Finding[]>>({});
  const [pinnedRefreshes, setPinnedRefreshes] = useState<
    Record<string, PinnedViewRefresh | null>
  >({});
  const [promotedViews, setPromotedViews] = useState<Record<string, PromotedView[]>>({});
  const [promotingBlockId, setPromotingBlockId] = useState<string | null>(null);
  const [modelEdgeReviews, setModelEdgeReviews] = useState<ModelEdgeReview[]>([]);
  const [reviewingEdgeKey, setReviewingEdgeKey] = useState<string | null>(null);
  const [promptViewPlans, setPromptViewPlans] = useState<
    Record<string, PromptViewPlan | null>
  >({});
  const [preflightRunning, setPreflightRunning] = useState(false);
  const [detectionRunning, setDetectionRunning] = useState(false);
  const [exportRunning, setExportRunning] = useState(false);
  const [replayRunning, setReplayRunning] = useState(false);
  const [exportNotices, setExportNotices] = useState<Record<string, string>>({});
  const [quickCheckRunning, setQuickCheckRunning] = useState(false);
  const [dismissedQuickCheck, setDismissedQuickCheck] = useState<string | null>(null);
  const quickCheckInFlight = useRef<Promise<void> | null>(null);
  const selectedThreadId = useUiStore((state) => state.selectedThreadId);
  const setSelectedThreadId = useUiStore((state) => state.setSelectedThreadId);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const setSidebarCollapsed = useUiStore((state) => state.setSidebarCollapsed);
  const evidenceOpen = useUiStore((state) => state.evidenceOpen);
  const setEvidenceOpen = useUiStore((state) => state.setEvidenceOpen);
  const paletteOpen = useUiStore((state) => state.paletteOpen);
  const setPaletteOpen = useUiStore((state) => state.setPaletteOpen);
  const evidenceSelection = useUiStore((state) => state.evidenceSelection);
  const setEvidenceSelection = useUiStore((state) => state.setEvidenceSelection);
  const setWorkbenchSegment = useUiStore((state) => state.setWorkbenchSegment);
  const onboardingVersion = useUiStore((state) => state.onboardingVersion);
  const completeOnboarding = useUiStore((state) => state.completeOnboarding);
  const quickChecksEnabled = useUiStore((state) => state.quickChecksEnabled);
  const setQuickChecksEnabled = useUiStore((state) => state.setQuickChecksEnabled);
  const { snapshot: readiness, refresh: refreshReadiness } = useReadiness();

  const selectedThread = useMemo(
    () => threads.find((thread) => thread.id === selectedThreadId) ?? null,
    [selectedThreadId, threads],
  );
  const selectedRunId = selectedThread ? runs[selectedThread.id]?.id ?? null : null;
  const currentQuickCheck = useMemo(
    () => quickCheckIssue(readiness, inference),
    [readiness, inference],
  );

  const runQuickChecks = useCallback(async (manual = false) => {
    if (!isDesktopRuntime()) return;
    if (quickCheckInFlight.current) return quickCheckInFlight.current;
    setQuickCheckRunning(true);
    const operation = (async () => {
      try {
        const [nextInference] = await Promise.all([
          quickInferenceStatus(manual),
          refreshReadiness(),
        ]);
        setInference(nextInference);
      } catch (quickCheckError) {
        if (manual) setError(errorMessage(quickCheckError));
      } finally {
        setQuickCheckRunning(false);
        quickCheckInFlight.current = null;
      }
    })();
    quickCheckInFlight.current = operation;
    return operation;
  }, [refreshReadiness]);

  useEffect(() => {
    const openSources = () => setSourcesOpen(true);
    const openCatalogue = () => setGuideDialogOpen(true);
    const openCoverage = () => {
      setWorkbenchSegment('coverage');
      setEvidenceOpen(true);
    };
    const openEvidence = (event: Event) => {
      const cardId = (event as CustomEvent<unknown>).detail;
      if (typeof cardId !== 'string') return;
      setEvidenceSelection({ kind: 'card', cardId });
      setEvidenceOpen(true);
    };
    const openGuidedSurface = (event: Event) => {
      const surface = (event as CustomEvent<Surface>).detail;
      if (!surface || typeof surface.kind !== 'string') return;
      if (surface.kind === 'sample_workspace') {
        void handleSwitchWorkspace('sample');
        return;
      }
      setGuidedSurface(surface);
      if (surface.kind !== 'create_report') {
        setSourcesOpen(false);
        setSelectedThreadId(null);
      }
    };
    const openFollowUpPlan = (event: Event) => {
      const plan = (event as CustomEvent<SkillPlan>).detail;
      if (plan?.id) setPendingSkillPlan(plan);
    };
    const openPeerPicker = (event: Event) => {
      const detail = (event as CustomEvent<{
        threadId?: string;
        entityId?: string;
        action?: FollowUpAction;
        label?: string;
      }>).detail;
      if (!detail?.threadId || !detail.entityId || !detail.action || !detail.label) return;
      setSelectedThreadId(detail.threadId);
      setPeerUnlock({
        threadId: detail.threadId,
        entityId: detail.entityId,
        action: detail.action,
        label: detail.label,
      });
    };
    const completeFollowUp = (event: Event) => {
      const detail = (event as CustomEvent<{ threadId?: string; outcome?: ActionOutcome }>).detail;
      const threadId = detail?.threadId;
      if (!threadId) return;
      if (detail.outcome?.kind === 'run') {
        const run = detail.outcome.run;
        setRuns((current) => ({ ...current, [threadId]: run }));
      }
      void Promise.all([
        listThreadMessages(threadId),
        listArtifacts(threadId),
        listTerminalBlocks(threadId),
      ]).then(([messages, artifacts, terminalBlocks]) => {
        setThreadMessages((current) => ({ ...current, [threadId]: messages }));
        setThreadArtifacts((current) => ({ ...current, [threadId]: artifacts }));
        setBlocks((current) => ({ ...current, [threadId]: terminalBlocks }));
      }).catch((followUpError: unknown) => setError(errorMessage(followUpError)));
    };
    window.addEventListener(appEvent('open-sources'), openSources);
    window.addEventListener(appEvent('open-catalogue'), openCatalogue);
    window.addEventListener(appEvent('open-coverage'), openCoverage);
    window.addEventListener(appEvent('open-evidence'), openEvidence);
    window.addEventListener(appEvent('guided-surface'), openGuidedSurface);
    window.addEventListener(appEvent('follow-up-plan'), openFollowUpPlan);
    window.addEventListener(appEvent('open-peer-picker'), openPeerPicker);
    window.addEventListener(appEvent('follow-up-complete'), completeFollowUp);
    return () => {
      window.removeEventListener(appEvent('open-sources'), openSources);
      window.removeEventListener(appEvent('open-catalogue'), openCatalogue);
      window.removeEventListener(appEvent('open-coverage'), openCoverage);
      window.removeEventListener(appEvent('open-evidence'), openEvidence);
      window.removeEventListener(appEvent('guided-surface'), openGuidedSurface);
      window.removeEventListener(appEvent('follow-up-plan'), openFollowUpPlan);
      window.removeEventListener(appEvent('open-peer-picker'), openPeerPicker);
      window.removeEventListener(appEvent('follow-up-complete'), completeFollowUp);
    };
  }, [setEvidenceOpen, setEvidenceSelection, setSelectedThreadId, setWorkbenchSegment]);

  useEffect(() => {
    if (!isDesktopRuntime() || !inference.egressActive) {
      setEgressSummary(null);
      return;
    }
    let active = true;
    getEgressSummary(selectedRunId)
      .then((summary) => {
        if (active) setEgressSummary(summary);
      })
      .catch((summaryError: unknown) => {
        if (active) setError(errorMessage(summaryError));
      });
    return () => {
      active = false;
    };
  }, [inference, selectedRunId]);

  useEffect(() => {
    if (!loading && isDesktopRuntime() && onboardingVersion < 1) setOnboardingOpen(true);
  }, [loading, onboardingVersion]);

  useEffect(() => {
    if (!quickChecksEnabled || loading || !isDesktopRuntime()) return;
    const checkWhenVisible = () => {
      if (document.visibilityState === 'visible') void runQuickChecks();
    };
    const interval = window.setInterval(checkWhenVisible, 60_000);
    document.addEventListener('visibilitychange', checkWhenVisible);
    return () => {
      window.clearInterval(interval);
      document.removeEventListener('visibilitychange', checkWhenVisible);
    };
  }, [loading, quickChecksEnabled, runQuickChecks]);

  useEffect(() => {
    if (!currentQuickCheck || currentQuickCheck.key !== dismissedQuickCheck) {
      setDismissedQuickCheck(null);
    }
  }, [currentQuickCheck, dismissedQuickCheck]);

  useEffect(() => {
    let active = true;
    let unlistenReindex: (() => void) | undefined;
    let unlistenInference: (() => void) | undefined;
    async function load() {
      if (!isDesktopRuntime()) {
        if (active) {
          setHealth('Browser preview · native services unavailable');
          setLoading(false);
        }
        return;
      }
      try {
        const [nextThreads, nextHealth, nextReindex, nextInference, nextWorkspace] = await Promise.all([
          listThreads(),
          getHealth(),
          getReindexStatus(),
          getInferenceStatus(),
          getWorkspaceState(),
        ]);
        if (!active) return;
        setThreads(nextThreads);
        setHealth(nextHealth);
        setReindex(nextReindex);
        setInference(nextInference);
        setWorkspace(nextWorkspace);
        if (
          selectedThreadId &&
          !nextThreads.some((thread) => thread.id === selectedThreadId)
        ) {
          setSelectedThreadId(nextThreads[0]?.id ?? null);
        }
        [unlistenReindex, unlistenInference] = await Promise.all([
          onReindexStatusChanged(setReindex),
          onInferenceStatusChanged(setInference),
        ]);
        const [latestReindex, latestInference] = await Promise.all([
          getReindexStatus(),
          getInferenceStatus(),
        ]);
        if (active) {
          setReindex(latestReindex);
          setInference(latestInference);
        }
      } catch (loadError) {
        if (active) setError(errorMessage(loadError));
      } finally {
        if (active) setLoading(false);
      }
    }
    void load();
    return () => {
      active = false;
      unlistenReindex?.();
      unlistenInference?.();
    };
  }, [selectedThreadId, setSelectedThreadId]);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let unlisten: (() => void) | undefined;
    void onConversationToken((token) => {
      setConversationStreaming((current) => ({
        ...current,
        [token.threadId]: `${current[token.threadId] ?? ''}${token.delta}`,
      }));
    }).then((next) => {
      unlisten = next;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let unlisten: (() => void) | undefined;
    void onConversationProgress((progress) => {
      setConversationProgress((current) => ({
        ...current,
        [progress.threadId]: progress.detail,
      }));
    }).then((next) => {
      unlisten = next;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    if (!selectedThreadId || !isDesktopRuntime()) return;
    let active = true;
    getLatestRun(selectedThreadId)
      .then(async (run) => {
        if (active) {
          setRuns((current) => ({ ...current, [selectedThreadId]: run }));
        }
        const runFindings = run ? await listFindings(run.id) : [];
        if (active) {
          setFindings((current) => ({
            ...current,
            [selectedThreadId]: runFindings,
          }));
        }
      })
      .catch((runError: unknown) => {
        if (active) setError(errorMessage(runError));
      });
    listTerminalBlocks(selectedThreadId)
      .then((items) => {
        if (active) {
          setBlocks((current) => ({ ...current, [selectedThreadId]: items }));
        }
      })
      .catch((blockError: unknown) => {
        if (active) setError(errorMessage(blockError));
      });
    listThreadMessages(selectedThreadId)
      .then(async (items) => {
        if (active) {
          setThreadMessages((current) => {
            const existing = current[selectedThreadId] ?? [];
            if (existing.some((message) => message.id.startsWith('optimistic-'))) {
              return current;
            }
            return { ...current, [selectedThreadId]: items };
          });
          const reports = await Promise.all(items.filter((message) => message.role === 'assistant').map(async (message) => [message.id, await getFetchReport(message.id)] as const));
          if (active) setFetchReports((current) => ({ ...current, ...Object.fromEntries(reports.filter((entry): entry is readonly [string, FetchReport] => entry[1] !== null)) }));
        }
      })
      .catch((messageError: unknown) => {
        if (active) setError(errorMessage(messageError));
      });
    listArtifacts(selectedThreadId)
      .then((items) => {
        if (active) {
          setThreadArtifacts((current) => ({ ...current, [selectedThreadId]: items }));
        }
      })
      .catch((artifactError: unknown) => {
        if (active) setError(errorMessage(artifactError));
      });
    listPromotedViews(selectedThreadId)
      .then((items) => {
        if (active) {
          setPromotedViews((current) => ({ ...current, [selectedThreadId]: items }));
        }
      })
      .catch((viewError: unknown) => {
        if (active) setError(errorMessage(viewError));
      });
    listModelEdgeReviews()
      .then((items) => {
        if (active) setModelEdgeReviews(items);
      })
      .catch((reviewError: unknown) => {
        if (active) setError(errorMessage(reviewError));
      });
    return () => {
      active = false;
    };
  }, [selectedThreadId]);

  useEffect(() => {
    const threadId = selectedThread?.id;
    if (!threadId || !selectedThread.pinned || !isDesktopRuntime()) {
      if (threadId) {
        setPinnedRefreshes((current) => ({ ...current, [threadId]: null }));
      }
      return;
    }
    let active = true;
    refreshPinnedThread(threadId)
      .then((refresh) => {
        if (active) {
          setPinnedRefreshes((current) => ({ ...current, [threadId]: refresh }));
        }
      })
      .catch((refreshError: unknown) => {
        if (active) setError(errorMessage(refreshError));
      });
    return () => {
      active = false;
    };
  }, [selectedThread?.id, selectedThread?.pinned]);

  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent) {
      const target = event.target;
      const isTyping =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen(true);
      } else if (
        (event.metaKey || event.ctrlKey) &&
        event.shiftKey &&
        event.key.toLowerCase() === 'n'
      ) {
        event.preventDefault();
        setSelectedThreadId(null);
      } else if (
        (event.metaKey || event.ctrlKey) &&
        (event.key === '\\' || event.key.toLowerCase() === 'e')
      ) {
        event.preventDefault();
        setEvidenceOpen(!evidenceOpen);
      } else if (!isTyping && ['j', 'k'].includes(event.key) && threads.length > 0) {
        event.preventDefault();
        const index = Math.max(
          0,
          threads.findIndex((thread) => thread.id === selectedThreadId),
        );
        const delta = event.key === 'j' ? 1 : -1;
        const next = threads[(index + delta + threads.length) % threads.length];
        setSelectedThreadId(next.id);
      }
    }
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    evidenceOpen,
    selectedThreadId,
    setEvidenceOpen,
    setPaletteOpen,
    setSelectedThreadId,
    threads,
  ]);

  async function handleQuickStart(
    prompt: string,
    attachments: File[],
    deepResearch: boolean,
    kind: ThreadKind,
    pasted: PastedGrid | null = null,
  ) {
    const fallback = kind === 'surveillance' ? 'Run preflight' : 'Review the attached files and summarize the available evidence.';
    const normalized = (prompt.trim() || fallback)
      .replace(/\s+/gu, ' ');
    if (!normalized || (attachments.length === 0 && !pasted && !prompt.trim())) return;
    let createdThreadId: string | null = null;
    try {
      setError(null);
      for (const attachment of attachments.filter((file) => file.name.toLowerCase().endsWith('.xlsx'))) {
        const bytes = Array.from(new Uint8Array(await attachment.arrayBuffer()));
        await importPortfolioWorkbook(attachment.name, bytes);
      }
      const thread = await createThread({
        title: quickThreadTitle(normalized),
        scope: 'New analysis',
        period: null,
        kind,
      });
      setThreads((current) => [thread, ...current]);
      setSelectedThreadId(thread.id);
      createdThreadId = thread.id;
      for (const attachment of attachments.filter((file) => file.name.toLowerCase().endsWith('.pdf'))) {
        const bytes = new Uint8Array(await attachment.arrayBuffer());
        const extraction = await extractPdfText(bytes);
        await importThreadPdf(
          thread.id,
          attachment.name,
          Array.from(bytes),
          extraction.pageCount,
          extraction.chunks,
        );
      }
      if (pasted) await importPastedTable(thread.id, pasted.raw, pasted.cells);

      if (kind === 'surveillance') await handlePreflight(thread);
      else await handleThreadEntry(thread, normalized, performance.now(), deepResearch);
    } catch (startError) {
      setError(errorMessage(startError));
      if (createdThreadId) {
        const threadId = createdThreadId;
        void listThreadMessages(threadId).then((items) => {
          setThreadMessages((current) => ({ ...current, [threadId]: items }));
        });
      }
    } finally {
      // Per-turn cleanup is owned by handleThreadEntry.
    }
  }

  async function handleCreateReport(request: StartReportRequest) {
    try {
      setError(null);
      setGuidedSurface(null);
      let thread = selectedThread;
      if (!thread) {
        thread = await createThread({
          title: request.entityId ? `Report · ${request.entityId}` : 'New report',
          scope: request.entityId ?? 'New analysis',
          period: null,
          kind: 'review',
        });
        setThreads((current) => [thread!, ...current]);
        setSelectedThreadId(thread.id);
      }
      const result = await createThreadDocumentReport(thread.id, reportDocumentRequest(request, workspace.id === 'sample'));
      const [artifacts, messages] = await Promise.all([
        listArtifacts(thread.id),
        listThreadMessages(thread.id),
      ]);
      setThreadArtifacts((current) => ({ ...current, [thread!.id]: artifacts }));
      setThreadMessages((current) => ({ ...current, [thread!.id]: messages }));
      const artifact = result.artifacts[0];
      if (artifact) {
        setEvidenceOpen(true);
        setWorkbenchSegment('outputs');
        setEvidenceSelection({ kind: 'artifact', artifactId: artifact.id, view: 'preview' });
      }
    } catch (reportError) {
      setError(errorMessage(reportError));
    }
  }

  function showWorkspace(nextWorkspace: WorkspaceState) {
    setWorkspace(nextWorkspace);
    setThreads([]);
    setSelectedThreadId(null);
    setGuidedSurface(null);
    setSourcesOpen(false);
    setThreadMessages({});
    setThreadArtifacts({});
    setBlocks({});
    setRuns({});
    setFindings({});
  }

  async function handleSwitchWorkspace(id: 'primary' | 'sample') {
    if (workspaceSwitching) return;
    setWorkspaceSwitching(true);
    try {
      setError(null);
      const nextWorkspace = await switchWorkspace(id);
      showWorkspace(nextWorkspace);
      setThreads(await listThreads());
    } catch (workspaceError) {
      setError(errorMessage(workspaceError));
    } finally {
      setWorkspaceSwitching(false);
    }
  }

  async function handleResetSampleWorkspace() {
    if (workspaceSwitching) return;
    setWorkspaceSwitching(true);
    try {
      setError(null);
      const nextWorkspace = await resetSampleWorkspace();
      showWorkspace(nextWorkspace);
      setThreads(await listThreads());
    } catch (workspaceError) {
      setError(errorMessage(workspaceError));
    } finally {
      setWorkspaceSwitching(false);
    }
  }

  async function handlePin(thread: ThreadSummary) {
    try {
      const updated = await setThreadPinned(thread.id, !thread.pinned);
      setThreads((current) =>
        current
          .map((item) => (item.id === updated.id ? updated : item))
          .sort(sortThreads),
      );
    } catch (pinError) {
      setError(errorMessage(pinError));
    }
  }

  async function handleDeleteThread(thread: ThreadSummary) {
    if (!window.confirm(`Archive “${thread.title}”? Its messages, runs, and outputs stay in local history.`)) {
      return;
    }
    try {
      setError(null);
      await deleteThread(thread.id);
      const remaining = threads.filter((item) => item.id !== thread.id);
      setThreads(remaining);
      setThreadMessages((current) => {
        const next = { ...current };
        delete next[thread.id];
        return next;
      });
      setThreadArtifacts((current) => {
        const next = { ...current };
        delete next[thread.id];
        return next;
      });
      setRespondingThreads((current) => {
        const next = { ...current };
        delete next[thread.id];
        return next;
      });
      if (selectedThreadId === thread.id) {
        setSelectedThreadId(remaining[0]?.id ?? null);
      }
    } catch (deleteError) {
      setError(errorMessage(deleteError));
    }
  }

  async function handlePrepareSkill(skill: SkillManifest) {
    try {
      setError(null);
      let targetThread = selectedThread;
      if (!targetThread) {
        targetThread = await createThread({
          title: skill.title,
          scope: 'New analysis',
          period: null,
          kind: 'review',
        });
        setThreads((current) => [targetThread!, ...current]);
        setSelectedThreadId(targetThread.id);
      }
      const request = targetThread.scope.trim()
        ? `Use the current thread scope: ${targetThread.scope.trim()}`
        : 'Use the current thread scope';
      const plan = await planSkill(targetThread.id, skill.id, request);
      setPendingSkillPlan(plan);
      setGuideDialogOpen(false);
    } catch (planError) {
      setError(errorMessage(planError));
    }
  }

  async function handleExecuteSkill(plan: SkillPlan) {
    if (!selectedThread || selectedThread.id !== plan.threadId) return;
    const hadArtifacts = (threadArtifacts[selectedThread.id] ?? []).length > 0;
    const revealCreatedArtifact = !hadArtifacts || evidenceOpen;
    setSkillExecutionBusy(true);
    try {
      setError(null);
      const created = await executeSkill(selectedThread.id, plan);
      const [items, messages] = await Promise.all([
        listArtifacts(selectedThread.id),
        listThreadMessages(selectedThread.id),
      ]);
      setThreadArtifacts((current) => ({ ...current, [selectedThread.id]: items }));
      setThreadMessages((current) => ({ ...current, [selectedThread.id]: messages }));
      setPendingSkillPlan(null);
      if (created[0] && revealCreatedArtifact) {
        setEvidenceSelection({ kind: 'artifact', artifactId: created[0].id, view: 'preview' });
      }
    } catch (executionError) {
      setError(errorMessage(executionError));
    } finally {
      setSkillExecutionBusy(false);
    }
  }

  async function refreshThreadArtifacts(threadId: string) {
    try {
      const items = await listArtifacts(threadId);
      setThreadArtifacts((current) => ({ ...current, [threadId]: items }));
    } catch (artifactError) {
      setError(errorMessage(artifactError));
    }
  }

  async function handleComposerEntry(
    input: string,
    enteredAt: number,
    deepResearch: boolean,
  ) {
    if (!selectedThread) return;
    await handleThreadEntry(selectedThread, input, enteredAt, deepResearch);
  }

  async function handleThreadEntry(
    thread: ThreadSummary,
    input: string,
    enteredAt: number,
    deepResearch: boolean,
  ) {
    const threadId = thread.id;
    setError(null);
    const routed = await routeInput(threadId, input);
    if (routed.route === 'terminal') {
      const block = await executeTerminalCommand(threadId, input, routed.parsed.canonicalText);
      setBlocks((current) => ({ ...current, [threadId]: [...(current[threadId] ?? []), block] }));
      await afterNextPaint();
      setPaintDurations((current) => ({ ...current, [block.id]: Math.max(0, Math.round(performance.now() - enteredAt)) }));
      setThreads(await listThreads());
      return;
    }
    if (routed.route === 'skill') {
      setPendingSkillPlan(routed.plan);
      return;
    }
    if (routed.route === 'skill_choice') {
      setGuideDialogOpen(true);
      const options = [routed.selection.skillId, ...routed.selection.alternatives].filter(Boolean);
      setError(options.length > 0 ? `Choose a skill: ${options.join(', ')}` : 'Choose a skill from the catalogue.');
      return;
    }
    if (routed.route === 'surveillance') {
      if (routed.action === 'preflight') await handlePreflight(thread);
      else if (routed.action === 'detect' || routed.action === 'review') await handleDetection(thread);
      else if (routed.action === 'export') await handleExport(thread);
      else await handlePinnedReplay(thread);
      return;
    }
    if (routed.route === 'coverage') {
      setCatalogueRoutes((current) => ({ ...current, [threadId]: { kind: 'coverage', card: routed.card } }));
      return;
    }
    if (routed.route === 'dataset') {
      await handleCatalogueSelect(threadId, routed.hit);
      return;
    }
    if (routed.route === 'dataset_choice') {
      setCatalogueRoutes((current) => ({ ...current, [threadId]: { kind: 'choice', hits: routed.hits } }));
      return;
    }
    const optimistic = optimisticUserMessage(threadId, input);
    setThreadMessages((current) => ({
      ...current,
      [threadId]: [...(current[threadId] ?? []), optimistic],
    }));
    setRespondingThreads((current) => ({ ...current, [threadId]: true }));
    setConversationStreaming((current) => ({ ...current, [threadId]: '' }));
    try {
      const report = routed.mode === 'research' && workspace.id !== 'sample' && !routed.frame.sources.includes('saudi_pack') ? await fetchOpenData(optimistic.id, routed.frame, false).catch(
        (fetchError: unknown): FetchReport => ({
          frame: routed.frame,
          receipts: [{ source: 'local', status: 'failed', rows: 0, asOf: null, message: errorMessage(fetchError), licence: '', attribution: '' }],
          nextActions: routed.frame.entities.length > 0 ? [] : [{ action: 'rephrase', suggestion: 'Choose an entity, metric, and period' }],
          offline: false,
        }),
      ) : null;
      const turn = await sendThreadMessage(threadId, optimistic.id, input, deepResearch);
      if (report) {
        setFetchReports((current) => {
          const next = { ...current, [turn.assistant.id]: report };
          delete next[optimistic.id];
          return next;
        });
      }
      if (turn.warning) {
        setConversationWarnings((current) => ({
          ...current,
          [turn.assistant.id]: turn.warning!,
        }));
      }
      setThreadMessages((current) => ({
        ...current,
        [threadId]: [
          ...(current[threadId] ?? []).filter((message) => message.id !== optimistic.id),
          turn.user,
          turn.assistant,
        ],
      }));
      await afterNextPaint();
      setPaintDurations((current) => ({
        ...current,
        [turn.assistant.id]: Math.max(0, Math.round(performance.now() - enteredAt)),
      }));
      setThreads(await listThreads());
    } catch (commandError) {
      const persisted = await listThreadMessages(threadId).catch(() => null);
      if (persisted) {
        setThreadMessages((current) => ({ ...current, [threadId]: persisted }));
      }
      setError(errorMessage(commandError));
      throw commandError;
    } finally {
      setRespondingThreads((current) => ({ ...current, [threadId]: false }));
      setConversationProgress((current) => {
        const next = { ...current };
        delete next[threadId];
        return next;
      });
      setConversationStreaming((current) => {
        const next = { ...current };
        delete next[threadId];
        return next;
      });
    }
  }

  useEffect(() => {
    if (sourcesOpen || !sourceQuestionDraft || sourceQuestionDraft.threadId !== selectedThreadId) return;
    const frame = requestAnimationFrame(() => {
      window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: sourceQuestionDraft.prompt }));
      setSourceQuestionDraft(null);
    });
    return () => cancelAnimationFrame(frame);
  }, [sourcesOpen, sourceQuestionDraft, selectedThreadId]);

  async function handleUseSourceDataset(dataset: CatalogueDataset) {
    try {
      let target = selectedThread;
      if (!target) {
        target = await createThread({ title: dataset.titleEn ?? dataset.nativeId, scope: 'Official data', period: null, kind: 'review' });
        const created = target;
        setThreads(current => [created, ...current]);
      }
      await handleCatalogueSelect(target.id, { dataset, score: 1, publisherChain: dataset.publisherNameEn ?? dataset.sourceId, hostState: 'unknown' });
      setSelectedThreadId(target.id);
      setSourcesOpen(false);
      setSourceQuestionDraft({ threadId: target.id, prompt: `[dataset:${dataset.datasetId}] Show the latest values and trends in ${dataset.titleEn ?? dataset.nativeId}` });
    } catch (value) { setError(errorMessage(value)); }
  }

  async function handleUseSource(selection: import('@/lib/ipc').SourceSelection) {
    if (selection.kind === 'dataset') { await handleUseSourceDataset(selection.dataset); return; }
    try {
      let target = selectedThread;
      if (!target) {
        target = await createThread({ title: selection.title, scope: 'Official publication', period: null, kind: 'review' });
        const created = target; setThreads(current => [created, ...current]);
      }
      setCatalogueRoutes(current => { const next = { ...current }; delete next[target.id]; return next; });
      setSelectedThreadId(target.id); setSourcesOpen(false);
      setSourceQuestionDraft({ threadId: target.id, prompt: `[document:${selection.documentId}] Summarise the key evidence in ${selection.title}` });
    } catch (value) { setError(errorMessage(value)); }
  }

  async function handleCatalogueSelect(threadId: string, hit: CatalogueSearchHit) {
    setError(null);
    let answer: DatasetAnswer | null = null;
    if (hit.dataset.level === 'l2' || hit.dataset.level === 'l3') {
      try { answer = await getDatasetAnswer(hit.dataset.datasetId); }
      catch (value) { setError(errorMessage(value)); }
    }
    setCatalogueRoutes((current) => ({
      ...current,
      [threadId]: { kind: 'dataset', hit, answer, outcome: null },
    }));
  }

  async function handleCatalogueFetch(threadId: string, hit: CatalogueSearchHit) {
    setError(null);
    try {
      const outcome = await fetchDataset(hit.dataset.datasetId);
      const answer = outcome.state === 'ready' ? await getDatasetAnswer(hit.dataset.datasetId) : null;
      setCatalogueRoutes((current) => ({
        ...current,
        [threadId]: { kind: 'dataset', hit: { ...hit, dataset: answer?.dataset ?? hit.dataset }, answer, outcome },
      }));
    } catch (value) { setError(errorMessage(value)); }
  }

  async function handleCancelConversation(threadId: string) {
    try {
      const cancelled = await cancelThreadMessage(threadId);
      if (cancelled) {
        setConversationProgress((current) => ({
          ...current,
          [threadId]: 'Stopping response',
        }));
      }
    } catch (cancelError) {
      setError(errorMessage(cancelError));
    }
  }

  async function handleRetryMessage(message: ThreadMessage) {
    if (!selectedThread || message.role !== 'user') return;
    const threadId = selectedThread.id;
    setRespondingThreads((current) => ({ ...current, [threadId]: true }));
    setConversationStreaming((current) => ({ ...current, [threadId]: '' }));
    try {
      setError(null);
      const turn = await retryThreadMessage(threadId, message.id);
      if (turn.warning) {
        setConversationWarnings((current) => ({
          ...current,
          [turn.assistant.id]: turn.warning!,
        }));
      }
      setThreadMessages((current) => ({
        ...current,
        [threadId]: [],
      }));
      const refreshed = await listThreadMessages(threadId);
      setThreadMessages((current) => ({ ...current, [threadId]: refreshed }));
      setThreads(await listThreads());
    } catch (retryError) {
      setError(errorMessage(retryError));
    } finally {
      setRespondingThreads((current) => ({ ...current, [threadId]: false }));
      setConversationProgress((current) => {
        const next = { ...current };
        delete next[threadId];
        return next;
      });
      setConversationStreaming((current) => {
        const next = { ...current };
        delete next[threadId];
        return next;
      });
    }
  }

  async function handlePinBlock(thread: ThreadSummary, blockId: string) {
    try {
      setError(null);
      await pinTerminalBlock(thread.id, blockId);
      setThreads(await listThreads());
    } catch (pinError) {
      setError(errorMessage(pinError));
    }
  }

  async function handlePromoteBlock(thread: ThreadSummary, blockId: string) {
    setPromotingBlockId(blockId);
    try {
      setError(null);
      const promoted = await promoteTerminalBlock(thread.id, blockId);
      setPromotedViews((current) => ({
        ...current,
        [thread.id]: [
          ...(current[thread.id] ?? []).filter(
            (item) => item.sourceBlockId !== promoted.sourceBlockId,
          ),
          promoted,
        ],
      }));
    } catch (promoteError) {
      setError(errorMessage(promoteError));
    } finally {
      setPromotingBlockId(null);
    }
  }

  async function handleModelEdgeReview(reviewKey: string, outcome: EdgeReviewOutcome) {
    setReviewingEdgeKey(reviewKey);
    try {
      setError(null);
      await reviewModelEdge(reviewKey, outcome);
      setModelEdgeReviews((current) =>
        current.filter((review) => review.reviewKey !== reviewKey),
      );
    } catch (reviewError) {
      setError(errorMessage(reviewError));
    } finally {
      setReviewingEdgeKey(null);
    }
  }

  async function handlePreflight(thread: ThreadSummary) {
    setPreflightRunning(true);
    setError(null);
    try {
      const run = await runPreflight(thread.id);
      setRuns((current) => ({ ...current, [thread.id]: run }));
      setFindings((current) => ({ ...current, [thread.id]: [] }));
    } catch (preflightError) {
      setError(errorMessage(preflightError));
    } finally {
      setPreflightRunning(false);
    }
  }

  async function handleDetection(thread: ThreadSummary) {
    setDetectionRunning(true);
    setError(null);
    try {
      const currentRun = runs[thread.id] ?? await runPreflight(thread.id);
      const reviewed = await runDetection(currentRun.id);
      const detectedFindings = await listFindings(reviewed.id);
      setRuns((current) => ({ ...current, [thread.id]: reviewed }));
      setFindings((current) => ({
        ...current,
        [thread.id]: detectedFindings,
      }));
    } catch (detectionError) {
      setError(errorMessage(detectionError));
    } finally {
      setDetectionRunning(false);
    }
  }

  async function handleExport(thread: ThreadSummary) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setExportRunning(true);
    setError(null);
    try {
      const saved = await saveReportExport(currentRun.id, `${thread.title} surveillance report`);
      if (!saved) return;
      const updated = await getLatestRun(thread.id);
      setRuns((current) => ({ ...current, [thread.id]: updated }));
      setExportNotices((current) => ({
        ...current,
        [thread.id]: `Saved ${saved.files.length} files to ${saved.directory}`,
      }));
    } catch (exportError) {
      setError(errorMessage(exportError));
    } finally {
      setExportRunning(false);
    }
  }

  async function handlePinnedReplay(thread: ThreadSummary) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setReplayRunning(true);
    setError(null);
    try {
      const replayed = await replayPinnedRun(currentRun.id);
      const replayedFindings = await listFindings(replayed.id);
      setRuns((current) => ({ ...current, [thread.id]: replayed }));
      setFindings((current) => ({ ...current, [thread.id]: replayedFindings }));
      setExportNotices((current) => ({
        ...current,
        [thread.id]: 'Pinned snapshot replayed with byte-identical findings.',
      }));
    } catch (replayError) {
      setError(errorMessage(replayError));
    } finally {
      setReplayRunning(false);
    }
  }

  async function handleFindingDismissal(
    thread: ThreadSummary,
    fingerprint: string,
    reason: string,
  ) {
    const currentRun = runs[thread.id];
    if (!currentRun) return;
    setError(null);
    try {
      await dismissFinding(currentRun.id, fingerprint, reason);
      const updated = await listFindings(currentRun.id);
      setFindings((current) => ({ ...current, [thread.id]: updated }));
    } catch (dismissError) {
      setError(errorMessage(dismissError));
      throw dismissError;
    }
  }

  const pinned = threads.filter((thread) => thread.pinned);
  const recent = threads.filter((thread) => !thread.pinned);

  return (
    <div className="app-shell">
      <aside className={sidebarCollapsed ? 'thread-rail collapsed' : 'thread-rail'}>
        <div className="rail-brand">
          <div className="brand-mark" aria-hidden="true">
            <img src={appLogo} alt="" />
          </div>
          {!sidebarCollapsed && (
            <div className="brand-copy">
              <strong>{PRODUCT_NAME}</strong>
              <span>Evidence workbench</span>
            </div>
          )}
          <button
            className="icon-button rail-collapse"
            type="button"
            aria-label={sidebarCollapsed ? 'Expand thread rail' : 'Collapse thread rail'}
            onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
          >
            {sidebarCollapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
          </button>
        </div>

        <nav className="rail-actions" aria-label="Thread actions">
          <button
            className="rail-primary-action"
            type="button"
            onClick={() => {
              setSourcesOpen(false);
              setSelectedThreadId(null);
            }}
          >
            <Plus />
            {!sidebarCollapsed && <span>New thread</span>}
            {!sidebarCollapsed && <kbd>Ctrl ⇧ N</kbd>}
          </button>
          <button
            className="rail-action"
            type="button"
            title={sidebarCollapsed ? 'Public data sources' : undefined}
            onClick={() => setSourcesOpen(true)}
          >
            <Database />
            {!sidebarCollapsed && <span>Sources</span>}
          </button>
          <button
            className="rail-action"
            type="button"
            onClick={() => setPaletteOpen(true)}
          >
            <Search />
            {!sidebarCollapsed && <span>Find anything</span>}
            {!sidebarCollapsed && <kbd>Ctrl K</kbd>}
          </button>
          <button
            className="rail-action"
            type="button"
            title={sidebarCollapsed ? 'Settings' : undefined}
            onClick={() => setIdeasSettingsOpen(true)}
          >
            <Settings2 />
            {!sidebarCollapsed && <span>Settings</span>}
          </button>
          <button
            className="rail-action"
            type="button"
            title={sidebarCollapsed ? 'Getting started' : undefined}
            onClick={() => setOnboardingOpen(true)}
          >
            <HelpCircle />
            {!sidebarCollapsed && <span>Getting started</span>}
          </button>
        </nav>

        <div className="thread-groups">
          {!sidebarCollapsed && pinned.length > 0 && (
            <ThreadGroup
              label="Pinned"
              threads={pinned}
              selectedThreadId={selectedThreadId}
              onSelect={(id) => {
                setSourcesOpen(false);
                setSelectedThreadId(id);
              }}
              onPin={handlePin}
              onDelete={handleDeleteThread}
              fixed
            />
          )}
          <ThreadGroup
            label={sidebarCollapsed ? undefined : 'Recent'}
            threads={recent}
            selectedThreadId={selectedThreadId}
            onSelect={(id) => {
              setSourcesOpen(false);
              setSelectedThreadId(id);
            }}
            onPin={handlePin}
            onDelete={handleDeleteThread}
            collapsed={sidebarCollapsed}
          />
          {!loading && threads.length === 0 && !sidebarCollapsed && (
            <p className="rail-empty">Threads will appear here after you create one.</p>
          )}
        </div>

        <div className="rail-footer">
          <div className="native-status" title={health}>
            <span
              className={health.startsWith('ready') && readiness?.portfolioDatabase.healthy !== false ? 'status-dot ready' : 'status-dot'}
            />
            {!sidebarCollapsed && <span>{readiness?.portfolioDatabase.healthy === false ? 'Workspace unavailable' : compactHealth(health)}</span>}
          </div>
          {!sidebarCollapsed && <span className="version-tag">v0.1</span>}
        </div>
      </aside>

      <main className="main-surface">
        {workspace.id === 'sample' && (
          <div className="sample-workspace-banner" role="status">
            <Sparkles />
            <strong>Sample workspace</strong>
            <span>Fictional data, kept apart from yours</span>
            <button type="button" disabled={workspaceSwitching} onClick={() => void handleResetSampleWorkspace()}>
              {workspaceSwitching ? 'Switching…' : 'Start the sample again'}
            </button>
            <button type="button" disabled={workspaceSwitching} onClick={() => void handleSwitchWorkspace('primary')}>
              {workspaceSwitching ? 'Switching…' : 'Return to my workspace'}
            </button>
          </div>
        )}
        {sourcesOpen ? <SourcesView onClose={() => setSourcesOpen(false)} onUseSource={selection => void handleUseSource(selection)} /> : <>
        {selectedThread && (
          <>
            <ReindexStrip status={reindex} />
            <InferenceStrip
              status={inference}
              summary={egressSummary}
              notice={inferenceNotice}
              onConfigure={() => setLlmDialogOpen(true)}
              onRetry={() => {
                setInference((current) => ({
                  ...current,
                  state: 'checking',
                  message: 'Checking the configured model and required capabilities…',
                }));
                void refreshInferenceStatus()
                  .then(setInference)
                  .catch((inferenceError: unknown) => setError(errorMessage(inferenceError)));
              }}
              onExport={() => {
                setInferenceNotice(null);
                void saveEgressLog()
                  .then((path) => {
                    if (path) setInferenceNotice(`Inference audit exported to ${path}`);
                  })
                  .catch((auditError: unknown) => setError(errorMessage(auditError)));
              }}
            />
          </>
        )}
        {quickChecksEnabled
          && currentQuickCheck
          && currentQuickCheck.key !== dismissedQuickCheck
          && (!selectedThread || currentQuickCheck.category !== 'model') && (
          <QuickCheckReminder
            issue={currentQuickCheck}
            busy={quickCheckRunning}
            onDismiss={() => setDismissedQuickCheck(currentQuickCheck.key)}
            onAction={() => {
              if (currentQuickCheck.action === 'retry_model') {
                void runQuickChecks(true);
              } else if (currentQuickCheck.action === 'configure_model') {
                setLlmDialogOpen(true);
              } else {
                setSourcesOpen(true);
              }
            }}
          />
        )}
        {error && !(quickChecksEnabled && currentQuickCheck?.category === 'storage' && currentQuickCheck.key !== dismissedQuickCheck && error.includes(readiness?.portfolioDatabase.reason ?? 'Portfolio database unavailable')) && (
          <div className="error-strip" role="alert">
            <CircleAlert />
            <span>{error}</span>
            <button type="button" aria-label="Dismiss error" onClick={() => setError(null)}>
              <X />
            </button>
          </div>
        )}

        {selectedThread ? (
          <ThreadWorkspace
            thread={selectedThread}
            run={runs[selectedThread.id] ?? null}
            findings={findings[selectedThread.id] ?? []}
            blocks={blocks[selectedThread.id] ?? []}
            messages={threadMessages[selectedThread.id] ?? []}
            catalogueRoute={catalogueRoutes[selectedThread.id] ?? null}
            fetchReports={fetchReports}
            artifacts={threadArtifacts[selectedThread.id] ?? []}
            responding={respondingThreads[selectedThread.id] ?? false}
            progressDetail={conversationProgress[selectedThread.id] ?? null}
            streamingContent={conversationStreaming[selectedThread.id] ?? ''}
            conversationWarnings={conversationWarnings}
            paintDurations={paintDurations}
            pinnedRefresh={pinnedRefreshes[selectedThread.id] ?? null}
            promotedViews={promotedViews[selectedThread.id] ?? []}
            modelEdgeReviews={modelEdgeReviews}
            promptViewPlan={promptViewPlans[selectedThread.id] ?? null}
            evidenceOpen={evidenceOpen}
            onToggleEvidence={() => setEvidenceOpen(!evidenceOpen)}
            onPreflight={() => void handlePreflight(selectedThread)}
            onDetect={() => void handleDetection(selectedThread)}
            onReplay={() => void handlePinnedReplay(selectedThread)}
            preflightRunning={preflightRunning}
            detectionRunning={detectionRunning}
            replayRunning={replayRunning}
            onBrowseSkills={() => setGuideDialogOpen(true)}
            onRunSkill={(skill) => void handlePrepareSkill(skill)}
            onSelectCatalogue={(hit) => void handleCatalogueSelect(selectedThread.id, hit)}
            onFetchCatalogue={(hit) => void handleCatalogueFetch(selectedThread.id, hit)}
            onExploreCatalogue={() => setSourcesOpen(true)}
            onPin={() => void handlePin(selectedThread)}
            onComposerEntry={handleComposerEntry}
            onCancelConversation={() => void handleCancelConversation(selectedThread.id)}
            onRetryMessage={(message) => void handleRetryMessage(message)}
            onPinBlock={(blockId) => void handlePinBlock(selectedThread, blockId)}
            onPromoteBlock={(blockId) => void handlePromoteBlock(selectedThread, blockId)}
            onReviewModelEdge={(reviewKey, outcome) =>
              void handleModelEdgeReview(reviewKey, outcome)
            }
            onExport={() => void handleExport(selectedThread)}
            exportRunning={exportRunning}
            promotingBlockId={promotingBlockId}
            reviewingEdgeKey={reviewingEdgeKey}
            exportNotice={exportNotices[selectedThread.id] ?? null}
            evidenceSelection={evidenceSelection}
            onSelectEvidence={setEvidenceSelection}
            onArtifactsChanged={() => void refreshThreadArtifacts(selectedThread.id)}
            onDismissFinding={(fingerprint, reason) =>
              handleFindingDismissal(selectedThread, fingerprint, reason)
            }
          />
        ) : (
          <StartScreen
            key={workspace.id}
            loading={loading}
            inference={inference}
            onStart={handleQuickStart}
            onOpenModel={() => setLlmDialogOpen(true)}
            onOpenGuide={() => setGuideDialogOpen(true)}
            onOpenSources={() => setSourcesOpen(true)}
            onOpenIdeasSettings={() => setIdeasSettingsOpen(true)}
            onResume={setSelectedThreadId}
            guidedSurface={guidedSurface}
            onOpenReport={(entityId) => setGuidedSurface({ kind: 'create_report', entityId })}
            onOpenSample={() => void handleSwitchWorkspace('sample')}
            settingsRevision={ideasSettingsRevision}
          />
        )}
        </>}
      </main>

      {paletteOpen && (
        <CommandPalette
          threads={threads}
          onClose={() => setPaletteOpen(false)}
          onCreate={() => {
            setPaletteOpen(false);
            setSelectedThreadId(null);
          }}
          onBrowseSkills={() => {
            setPaletteOpen(false);
            setGuideDialogOpen(true);
          }}
          onRunSkill={(skill) => void handlePrepareSkill(skill)}
          onSelect={(id) => {
            setSelectedThreadId(id);
            setPaletteOpen(false);
          }}
        />
      )}

      {llmDialogOpen && (
        <LlmConfigurationDialog
          status={inference}
          onClose={() => setLlmDialogOpen(false)}
          onStatus={setInference}
        />
      )}
      {ideasSettingsOpen && (
        <IdeasSettingsDialog
          onClose={() => setIdeasSettingsOpen(false)}
          onChanged={() => setIdeasSettingsRevision((revision) => revision + 1)}
        />
      )}
      {onboardingOpen && (
        <OnboardingDialog
          readiness={readiness}
          inference={inference}
          checking={quickCheckRunning}
          quickChecksEnabled={quickChecksEnabled}
          onQuickChecksChange={setQuickChecksEnabled}
          onConfigureModel={() => {
            completeOnboarding();
            setOnboardingOpen(false);
            setLlmDialogOpen(true);
          }}
          onOpenSources={() => {
            completeOnboarding();
            setOnboardingOpen(false);
            setSourcesOpen(true);
          }}
          onRecheck={() => void runQuickChecks(true)}
          onDone={() => {
            completeOnboarding();
            setOnboardingOpen(false);
          }}
          onSkip={() => {
            completeOnboarding();
            setOnboardingOpen(false);
          }}
        />
      )}
      {guideDialogOpen && (
        <SkillCatalogueDialog
          inferenceReady={inference.state === 'ready'}
          onClose={() => setGuideDialogOpen(false)}
          onRun={(skill) => void handlePrepareSkill(skill)}
        />
      )}
      {pendingSkillPlan && (
        <SkillPlanDialog
          plan={pendingSkillPlan}
          busy={skillExecutionBusy}
          onClose={() => setPendingSkillPlan(null)}
          onConfirm={(plan) => void handleExecuteSkill(plan)}
        />
      )}
      {peerUnlock && (
        <PeerPickerDialog
          entityId={peerUnlock.entityId}
          onClose={() => setPeerUnlock(null)}
          onConfirm={async (peers: ResearchCompany[]) => {
            if (peerUnlock.action.kind !== 'run_skill') {
              throw new Error('This unlock no longer maps to a skill action.');
            }
            const names = peers.map((peer) => peer.name);
            const actionParams = peerUnlock.action.params;
            const baseParameters = actionParams && typeof actionParams === 'object' && !Array.isArray(actionParams)
              ? actionParams
              : {};
            const plan = await planSkill(
              peerUnlock.threadId,
              peerUnlock.action.skillId,
              `${peerUnlock.action.request}. Selected peers: ${names.join(', ')}.`,
            );
            setPendingSkillPlan({
              ...plan,
              parameters: {
                ...baseParameters,
                peerIds: peers.map((peer) => peer.id),
              },
            });
            setPeerUnlock(null);
          }}
        />
      )}
      {guidedSurface?.kind === 'create_report' && (
        <CreateReportDialog
          entityId={guidedSurface.entityId}
          modelReady={inference.state === 'ready'}
          onPlan={(request) => {
            const options = reportDocumentRequest(request, workspace.id === 'sample').options;
            return selectedThread
              ? planThreadDocument(selectedThread.id, request.template, request.depth, options)
              : planWorkspaceDocument(request.template, request.depth, options);
          }}
          onClose={() => setGuidedSurface(null)}
          onConfirm={(request) => {
            void handleCreateReport(request);
          }}
        />
      )}
    </div>
  );
}

function ThreadWorkspace({
  thread,
  run,
  findings,
  blocks,
  messages,
  catalogueRoute,
  fetchReports,
  artifacts,
  responding,
  progressDetail,
  streamingContent,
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
  run: PersistedRun | null;
  findings: Finding[];
  blocks: TerminalBlock[];
  messages: ThreadMessage[];
  catalogueRoute: CatalogueRouteView | null;
  fetchReports: Record<string, FetchReport>;
  artifacts: ArtifactSummary[];
  responding: boolean;
  progressDetail: string | null;
  streamingContent: string;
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
  const blindSpots = blindSpotsFromRun(run);
  const suggestedFollowUp = useMemo(
    () => [...messages].reverse().find((message) => message.role === 'assistant')?.followUps[0] ?? null,
    [messages],
  );
  const reviewed = run?.steps.some(
    (step) => step.kind === 'review' && step.status === 'completed',
  );
  const runStepsWithFollowUps = run?.steps.filter((step) => step.followUps.length > 0) ?? [];
  const latestRunStepId = runStepsWithFollowUps.at(-1)?.id ?? null;
  const sourceKeys = new Set<string>();
  const workbenchCounts = messages.reduce((counts, message) => {
    if (!message.grounding) return counts;
    for (const card of message.grounding.cards) {
      sourceKeys.add(card.citation
        ? `${card.citation.documentId}:${card.citation.page}:${JSON.stringify(card.citation.bbox)}`
        : card.seriesKey
          ? `${card.seriesKey.entityId}:${card.seriesKey.metric}:${card.seriesKey.period}`
          : `${card.sourceKind}:${card.label}`);
    }
    counts.outputs += message.grounding.charts.length;
    counts.gaps += message.grounding.unsupported.length;
    return counts;
  }, { outputs: 0, gaps: 0 });
  workbenchCounts.outputs += artifacts.length;
  workbenchCounts.gaps += artifacts.reduce((total, artifact) => total + artifact.gaps.length, 0) + blindSpots.length;
  const surveillanceSteps: StepperItem[] = [
    { id: 'preflight', label: 'Preflight', status: preflightRunning ? 'running' : run ? 'completed' : 'idle', detail: run ? `${blindSpots.length} blind spots` : undefined },
    { id: 'detect', label: 'Detect', status: detectionRunning ? 'running' : run?.steps.some((step) => step.kind === 'detect' && step.status === 'completed') ? 'completed' : 'idle' },
    { id: 'review', label: 'Review', status: run?.steps.some((step) => step.kind === 'review' && step.status === 'completed') ? 'completed' : 'idle', detail: findings.length > 0 ? `${findings.length} findings` : undefined },
    { id: 'export', label: 'Export', status: exportRunning ? 'running' : run?.steps.some((step) => step.kind === 'export' && step.status === 'completed') ? 'completed' : 'idle' },
  ];
  return (
    <div className="thread-workspace">
      <header className="thread-header">
        <div>
          <div className="thread-title-line">
            <h1 dir="auto">{thread.title}</h1>
            {pinnedRefresh && (
              <span
                className={
                  pinnedRefresh.stale ? 'pinned-view-label stale' : 'pinned-view-label'
                }
              >
                <RotateCcw /> {pinnedRefresh.stale ? 'Older manifest' : 'Pinned exploratory'}
              </span>
            )}
          </div>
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
            <PanelRight /> {sourceKeys.size} {sourceKeys.size === 1 ? 'source' : 'sources'} · {workbenchCounts.outputs} {workbenchCounts.outputs === 1 ? 'output' : 'outputs'} · {workbenchCounts.gaps} {workbenchCounts.gaps === 1 ? 'gap' : 'gaps'}
          </button>
          <button className="icon-button" type="button" aria-label="Pin thread" onClick={onPin}>
            <Pin className={thread.pinned ? 'filled' : ''} />
          </button>
        </div>
      </header>
      {thread.kind === 'surveillance' && <div className="surveillance-strip"><Stepper items={surveillanceSteps} onStep={(step) => { if (step === 'preflight') onPreflight(); else if (step === 'detect' || step === 'review') onDetect(); else if (step === 'export') onExport(); }} />{thread.pinned && <button className="quiet-button" type="button" disabled={replayRunning} onClick={onReplay}><RotateCcw />{replayRunning ? 'Replaying…' : 'Replay pinned'}</button>}</div>}

      {runStepsWithFollowUps.map((step) => (
        <section className="run-step-next-steps" key={step.id} aria-label={`${step.kind.replaceAll('_', ' ')} next steps`}>
          <small>{step.kind.replaceAll('_', ' ')} · {step.status}</small>
          <FollowUpBar
            threadId={thread.id}
            anchorId={step.id}
            followUps={step.followUps}
            latest={step.id === latestRunStepId}
          />
        </section>
      ))}

      <div className={evidenceOpen ? 'workspace-grid evidence-visible' : 'workspace-grid'}>
        <section className="workspace-content">
          <div className="artifact-stack">
            {catalogueRoute && <CatalogueRoutePanel
              view={catalogueRoute}
              onSelect={onSelectCatalogue}
              onFetch={onFetchCatalogue}
              onExplore={onExploreCatalogue}
            />}
            {messages.length === 0 && !responding && !catalogueRoute && (
              <EmptyThreadSuggestions kind={thread.kind} onRun={onRunSkill} />
            )}
            {(messages.length > 0 || responding) && (
              <MessageList
                messages={messages}
                fetchReports={fetchReports}
                artifacts={artifacts}
                responding={responding}
                progressDetail={progressDetail}
                streamingContent={streamingContent}
                warnings={conversationWarnings}
                onRetry={onRetryMessage}
                onEvidence={(cardId) =>
                  onSelectEvidence({ kind: 'card', cardId })
                }
                onArtifact={(artifactId) => {
                  onSelectEvidence({ kind: 'artifact', artifactId, view: 'preview' });
                  if (!evidenceOpen) onToggleEvidence();
                }}
                onArtifactsChanged={onArtifactsChanged}
              />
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
            {run?.steps.some((step) => step.kind === 'detect' && step.status === 'completed') && (
              <FindingsList
                findings={findings}
                blindSpots={blindSpots}
                selectedFingerprint={
                  evidenceSelection?.kind === 'finding'
                    ? evidenceSelection.fingerprint
                    : null
                }
                onSelect={(findingFingerprint) =>
                  onSelectEvidence(
                    findingFingerprint
                      ? { kind: 'finding', fingerprint: findingFingerprint, rowId: null }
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
    <section className="panel model-edge-review-panel" aria-labelledby="model-edge-review-title">
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Relationship review</span>
          <h2 id="model-edge-review-title">
            {reviews.length} model-extracted {reviews.length === 1 ? 'edge' : 'edges'} need review
          </h2>
        </div>
        <span className="phase-pill"><BookOpenCheck /> Verbatim required</span>
      </div>
      <div className="model-edge-review-list">
        {reviews.map((review) => {
          const busy = reviewingKey === review.reviewKey;
          return (
            <article key={review.reviewKey}>
              <div className="model-edge-review-heading">
                <div>
                  <strong>{review.sourceName} → {review.targetName}</strong>
                  <span>
                    {review.kind.replaceAll('_', ' ')}
                    {review.period ? ` · ${review.period}` : ''}
                    {review.value ? ` · ${review.value}${review.unit ? ` ${review.unit}` : ''}` : ''}
                  </span>
                </div>
                <small>{Math.round(review.confidence * 100)}% extraction confidence</small>
              </div>
              <blockquote>{review.verbatim}</blockquote>
              <div className="model-edge-review-footer">
                <span>
                  <FileSearch /> {review.citation.documentId} · page {review.citation.page} ·{' '}
                  {review.citation.backendRecordId}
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
      <span className="thread-message-mark"><Sparkles /></span>
      <div>
        <p>{plan.explanation}</p>
        {plan.suggestedAlternative && <small>{plan.suggestedAlternative}</small>}
      </div>
    </div>
  );
}

function FindingsList({
  findings,
  blindSpots,
  selectedFingerprint,
  onSelect,
}: {
  findings: Finding[];
  blindSpots: BlindSpot[];
  selectedFingerprint: string | null;
  onSelect: (fingerprint: string) => void;
}) {
  const active = findings.filter(
    (finding) => !['dismissed', 'resolved'].includes(finding.lifecycle),
  );
  return (
    <section className="panel findings-panel" aria-labelledby="findings-title">
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Deterministic findings</span>
          <h2 id="findings-title">
            {active.length === 0
              ? 'No findings in the measured scope'
              : `${active.length} findings ready for review`}
          </h2>
        </div>
        <span className="phase-pill complete"><Check /> Computed locally</span>
      </div>
      {findings.length > 0 ? (
        <div className="finding-list">
          {findings.map((finding) => (
            <button
              className={
                selectedFingerprint === finding.fingerprint
                  ? 'finding-row selected'
                  : 'finding-row'
              }
              type="button"
              key={finding.fingerprint}
              onClick={() => onSelect(finding.fingerprint)}
            >
              <span className={`severity-icon ${finding.severity}`} aria-hidden="true">
                <CircleAlert />
              </span>
              <span className="finding-copy">
                <strong>{finding.headline}</strong>
                <small>{finding.detector.replaceAll('_', ' ')} · {finding.entities.join(', ')}</small>
              </span>
              <span className={`finding-lifecycle ${finding.lifecycle}`}>
                {lifecycleLabel(finding.lifecycle)}
              </span>
              <VerdictMark verdict={finding.verdict} />
              <span className={`finding-severity ${finding.severity}`}>
                {finding.severity} severity
              </span>
              <ChevronRight />
            </button>
          ))}
        </div>
      ) : (
        <div className="no-findings-state">
          <CircleDashed />
          <div>
            <strong>No detector crossed its configured threshold.</strong>
            <p>
              This is not a clean bill of health. Review coverage and the named blind spots below
              before relying on the result.
            </p>
          </div>
        </div>
      )}
      <div className="blind-spot-section">
        <span className="eyebrow">Coverage and blind spots</span>
        {blindSpots.length > 0 ? (
          blindSpots.map((spot) => (
            <div className="blind-spot-row" key={`${spot.detector}:${spot.reason}`}>
              <CircleAlert />
              <div>
                <strong>{spot.detector.replaceAll('_', ' ')}</strong>
                <span>{spot.reason}</span>
                {spot.affected_entities.length > 0 && (
                  <small>{spot.affected_entities.join(', ')}</small>
                )}
              </div>
            </div>
          ))
        ) : (
          <p>No detector-level blind spots were recorded for the indexed inputs.</p>
        )}
      </div>
    </section>
  );
}

function lifecycleLabel(lifecycle: Finding['lifecycle']) {
  return lifecycle.replaceAll('_', ' ');
}

function TerminalHistory({
  threadId,
  blocks,
  paintDurations = {},
  onPin,
  onPromote,
  promotedViews = [],
  promotingBlockId = null,
  title = 'Terminal blocks',
  titleId = 'terminal-history-title',
  ephemeral = false,
}: {
  threadId?: string;
  blocks: TerminalBlock[];
  paintDurations?: Record<string, number>;
  onPin?: (blockId: string) => void;
  onPromote?: (blockId: string) => void;
  promotedViews?: PromotedView[];
  promotingBlockId?: string | null;
  title?: string;
  titleId?: string;
  ephemeral?: boolean;
}) {
  return (
    <section className="edit-history" aria-labelledby={titleId}>
      <div className="section-divider"><span id={titleId}>{title}</span></div>
      {blocks.map((block, index) => {
        const promoted = promotedViews.find((view) => view.sourceBlockId === block.id);
        const paintDuration = paintDurations[block.id];
        return (
        <article
          className={promoted ? 'edit-entry terminal-block reportable' : 'edit-entry terminal-block'}
          key={block.id}
        >
          <div className="edit-entry-meta">
            <span>{ephemeral ? 'Refreshed from manifest' : 'You'}</span>
            <div>
              <time>
                {new Date(block.createdAt).toLocaleTimeString([], {
                  hour: '2-digit',
                  minute: '2-digit',
                })}
              </time>
              {onPin && (
                <button
                  className="block-pin"
                  type="button"
                  onClick={() => onPin(block.id)}
                  aria-label={`Pin ${block.canonical.canonicalText} as the thread view`}
                >
                  <Pin /> Pin view
                </button>
              )}
              {promoted ? (
                <span className="reportable-block-label">
                  <ShieldCheck /> Reportable · receipt v{promoted.artifact.receipt?.receiptVersion}
                </span>
              ) : onPromote ? (
                <button
                  className="block-promote"
                  type="button"
                  onClick={() => onPromote(block.id)}
                  disabled={promotingBlockId === block.id}
                  aria-label={`Promote ${block.canonical.canonicalText} to a reportable section`}
                >
                  <ShieldCheck />
                  {promotingBlockId === block.id ? 'Promoting…' : 'Promote'}
                </button>
              ) : null}
            </div>
          </div>
          <p>{block.input}</p>
          <div className="command-preview compact-preview">
            <span><Command /> Executed command</span>
            <code>{block.canonical.canonicalText}</code>
            <small>
              {ephemeral ? 'Read-only refresh' : 'Persisted'} · {block.output.message} ·{' '}
              {block.citations.length} citations ·{' '}
              {paintDuration === undefined ? (
                `${block.durationMs} ms native execution`
              ) : (
                <span className={paintDuration < 100 ? 'latency-ok' : 'latency-regression'}>
                  {paintDuration} ms Enter-to-paint
                </span>
              )}
            </small>
          </div>
          {block.output.rows.length > 0 && block.output.reason && <p role="status" className="source-warning">{block.output.reason}</p>}
          {block.output.chartNote && <p className="chart-methodology">{block.output.chartNote}</p>}
          {block.output.chart && block.output.chart.draft.kind.type !== 'table' && <ChartView spec={block.output.chart} />}
          {block.output.rows.length > 0 ? (
            <div className="terminal-result-scroll">
              <table className="terminal-result-table">
                <thead>
                  <tr>
                    {block.output.columns.map((column) => (
                      <th key={column}>{column.replaceAll('_', ' ')}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {block.output.rows.map((row, index) => (
                    <tr key={`${block.id}:${index}`}>
                      {block.output.columns.map((column) => (
                        <td key={column} dir="auto">{row[column] || '—'}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="terminal-empty-result">No indexed records matched this command.</p>
          )}
          {threadId && block.followUps.length > 0 && (
            <FollowUpBar
              threadId={threadId}
              anchorId={block.id}
              followUps={block.followUps}
              latest={index === blocks.length - 1}
            />
          )}
        </article>
        );
      })}
    </section>
  );
}

function PinnedViewCard({ refresh }: { refresh: PinnedViewRefresh }) {
  return (
    <section className={refresh.stale ? 'pinned-view-refresh stale' : 'pinned-view-refresh'}>
      <header>
        <div>
          <span><RotateCcw /> Refreshed pinned view</span>
          <p>The stored binding was rerun without adding a block to this thread’s audit history.</p>
        </div>
        <strong>
          {refresh.stale
            ? `Older manifest${refresh.currentPeriod ? ` · current ${refresh.currentPeriod}` : ''}`
            : 'Current'}
        </strong>
      </header>
      <TerminalHistory
        blocks={[refresh.block]}
        title="Live output"
        titleId="pinned-view-output-title"
        ephemeral
      />
    </section>
  );
}

export function StartScreen({
  loading,
  inference,
  onStart,
  onOpenModel,
  onOpenGuide,
  onOpenSources,
  onOpenIdeasSettings,
  onResume,
  guidedSurface,
  onOpenReport,
  onOpenSample,
  settingsRevision,
  initialStartModel,
  initialMoreWaysOpen = false,
  initialWhyIdeaId = null,
  initialNewIdeasAvailable = false,
}: {
  loading: boolean;
  inference: InferenceStatus;
  onStart: (
    prompt: string,
    attachments: File[],
    deepResearch: boolean,
    kind: ThreadKind,
    pasted?: PastedGrid | null,
  ) => Promise<void>;
  onOpenModel: () => void;
  onOpenGuide: () => void;
  onOpenSources: () => void;
  onOpenIdeasSettings: () => void;
  onResume: (threadId: string) => void;
  guidedSurface: Surface | null;
  onOpenReport: (entityId: string | null) => void;
  onOpenSample: () => void;
  settingsRevision: number;
  initialStartModel?: GuidedStartModel;
  initialMoreWaysOpen?: boolean;
  initialWhyIdeaId?: string | null;
  initialNewIdeasAvailable?: boolean;
}) {
  const [input, setInput] = useState('');
  const [attachments, setAttachments] = useState<File[]>([]);
  const [deepResearch, setDeepResearch] = useState(false);
  const [threadKind, setThreadKind] = useState<ThreadKind>('view');
  const [attachmentError, setAttachmentError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [startModel, setStartModel] = useState<GuidedStartModel | null>(initialStartModel ?? null);
  const [ideaPage, setIdeaPage] = useState(0);
  const [whyIdeaId, setWhyIdeaId] = useState<string | null>(initialWhyIdeaId);
  const [moreWaysOpen, setMoreWaysOpen] = useState(initialMoreWaysOpen);
  const [watchlistOpen, setWatchlistOpen] = useState(false);
  const [watchlistText, setWatchlistText] = useState('');
  const [pastedGrid, setPastedGrid] = useState<PastedGrid | null>(null);
  const [attachmentChoice, setAttachmentChoice] = useState(false);
  const [newIdeasAvailable, setNewIdeasAvailable] = useState(initialNewIdeasAvailable);
  const [newsList, setNewsList] = useState<{ company: string; articles: TrendArticle[] } | null>(null);
  const [newsListError, setNewsListError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const ideasInteracting = useRef(false);
  const visibleIdeaIds = useRef<Set<string>>(new Set());
  const visitStartedAt = useRef(Math.floor(Date.now() / 1000));
  const scopedEntityId = guidedSurface?.kind === 'idea_sheet' ? guidedSurface.entityId : null;

  useEffect(() => {
    if (initialStartModel) return;
    if (!isDesktopRuntime() || typeof getStartModel !== 'function') return;
    let active = true;
    void getStartModel(ideaPage, scopedEntityId, visitStartedAt.current).then((model) => {
      if (active) setStartModel(model);
    }).catch(() => undefined);
    return () => { active = false; };
  }, [ideaPage, initialStartModel, scopedEntityId, settingsRevision]);

  useEffect(() => {
    if (initialStartModel) return;
    if (!isDesktopRuntime() || scopedEntityId) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void onStartModelUpdated(() => {
      if (!active) return;
      if (ideasInteracting.current) {
        setNewIdeasAvailable(true);
        return;
      }
      void getStartModel(ideaPage, null, visitStartedAt.current).then((model) => {
        if (active) setStartModel(model);
      }).catch(() => undefined);
    }).then((next) => {
      if (active) unlisten = next;
      else next();
    }).catch(() => undefined);
    void getIdeaSettings().then((settings) => {
      if (active && settings.refreshOnLaunch) return startIdeaTrendRefresh(false);
      return false;
    }).catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [ideaPage, initialStartModel, scopedEntityId]);

  useEffect(() => {
    if (guidedSurface?.kind === 'watchlist_editor') setWatchlistOpen(true);
    if (guidedSurface?.kind === 'paste_table') textareaRef.current?.focus();
  }, [guidedSurface]);

  async function submit(event?: FormEvent, selectedPrompt?: string) {
    event?.preventDefault();
    const prompt = selectedPrompt ?? input.trim();
    if (!prompt && attachments.length > 0 && !pastedGrid && threadKind !== 'surveillance') {
      setAttachmentChoice(true);
      return;
    }
    const normalized = prompt || (pastedGrid ? 'Check these pasted figures against available evidence.' : '');
    if ((!normalized && attachments.length === 0 && threadKind !== 'surveillance') || loading || submitting) return;
    setSubmitting(true);
    try {
      await onStart(normalized, attachments, deepResearch, threadKind, pastedGrid);
      setInput('');
      setAttachments([]);
      setPastedGrid(null);
      setAttachmentChoice(false);
    } finally {
      setSubmitting(false);
    }
  }

  function addAttachments(files: FileList | null) {
    if (!files) return;
    const incoming = Array.from(files);
    if (incoming.some((file) => !/\.(pdf|xlsx)$/iu.test(file.name))) {
      setAttachmentError('Attach PDF source documents or XLSX portfolio workbooks.');
      return;
    }
    if (incoming.some((file) => file.size > 100 * 1024 * 1024)) {
      setAttachmentError('Each attachment must be 100 MB or smaller.');
      return;
    }
    setAttachmentError(null);
    setAttachments((current) => {
      const next = [...current];
      for (const file of incoming) {
        if (!next.some((item) => item.name === file.name && item.size === file.size)) next.push(file);
      }
      return next.slice(0, 8);
    });
  }

  function onKeyDown(event: ReactKeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void submit();
    }
  }

  function onPaste(event: ReactClipboardEvent<HTMLTextAreaElement>) {
    const parsed = parsePastedGrid(event.clipboardData);
    if (!parsed) return;
    event.preventDefault();
    setPastedGrid(parsed);
    setAttachmentError(null);
  }

  async function saveWatchlist() {
    const names = watchlistText.split(/\r?\n/gu).map((name) => name.trim()).filter(Boolean);
    if (names.length === 0) return;
    setSubmitting(true);
    try {
      await importManualPortfolioEntities(names);
      setWatchlistText('');
      setWatchlistOpen(false);
      if (typeof getStartModel === 'function') setStartModel(await getStartModel(0, scopedEntityId, visitStartedAt.current));
      setIdeaPage(0);
    } catch (watchlistError) {
      setAttachmentError(errorMessage(watchlistError));
    } finally {
      setSubmitting(false);
    }
  }

  const backendIdeas = startModel?.ideas.ideas ?? [];
  const ideasOff = startModel?.notice?.dismissKey === 'ideas-off';
  useEffect(() => {
    const next = new Set<string>();
    for (const tile of backendIdeas) {
      if (tile.kind !== 'idea' || tile.idea.entity.sample) continue;
      next.add(tile.idea.id);
      if (!visibleIdeaIds.current.has(tile.idea.id)) {
        void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'shown').catch(() => undefined);
      }
    }
    visibleIdeaIds.current = next;
  }, [backendIdeas]);
  const fallbackIdeas = [
    ['sample-al-noor', 'Al Noor Materials', 'Materials', 'Three annual periods and planted integrity issues are ready offline.', 'Sample'],
    ['sample-gulf-logistics', 'Gulf Horizon Logistics', 'Transportation', 'A maturity profile and related-party links are ready offline.', 'Sample'],
    ['sample-najd-retail', 'Najd Retail Group', 'Consumer', 'A cross-source disagreement is ready to investigate offline.', 'Sample'],
    ['add-companies', 'Add companies you follow', 'Your work', 'Type names; no workbook is required.', 'Ready'],
    ['paste-figures', 'Paste figures to check', 'Your data', 'Copy a table from a spreadsheet or web page.', 'Ready'],
    ['create-report', 'Create a detailed report', 'Documents', 'Preview the outline before the deterministic job starts.', 'Ready'],
  ] as const;
  const statusText = startModel?.statusLine.text.map((part) => part.kind === 'text' ? part.text : part.name).join(' ')
    ?? 'No files needed. Your local work and sample are ready.';
  const ideaMixSubtitle = startModel ? ({
    mixed: "From your work and what's moving this week",
    trends_only: "What's moving this week",
    work_only: 'From your work',
    sample: 'Sample companies',
  } as const)[startModel.ideas.mix] : 'Ready offline';
  const mentionContext = mentionFragment(input, textareaRef.current?.selectionStart ?? input.length);

  function insertMention(company: { id: string; name: string }) {
    if (!mentionContext) return;
    const next = `${input.slice(0, mentionContext.at)}@${company.name} ${input.slice(mentionContext.cursor)}`;
    const cursor = mentionContext.at + company.name.length + 2;
    setInput(next);
    window.requestAnimationFrame(() => {
      textareaRef.current?.focus();
      textareaRef.current?.setSelectionRange(cursor, cursor);
    });
  }

  function runFallbackIdea(id: string, name: string) {
    if (id.startsWith('sample-')) { onOpenSample(); return; }
    if (id === 'add-companies') { setWatchlistOpen(true); return; }
    if (id === 'paste-figures') { textareaRef.current?.focus(); return; }
    if (id === 'create-report') { onOpenReport(null); return; }
    void submit(undefined, `Show what exists for ${name} and suggest the next useful check.`);
  }

  function runBackendIdea(tile: GuidedStartModel['ideas']['ideas'][number]) {
    if (tile.kind === 'add_companies') { setWatchlistOpen(true); return; }
    if (tile.kind === 'paste_figures') { textareaRef.current?.focus(); return; }
    if (tile.kind === 'create_report') { onOpenReport(null); return; }
    if (tile.idea.entity.sample && !startModel?.sample.active) { onOpenSample(); return; }
    void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'opened').catch(() => undefined);
    if (tile.idea.primary.action.kind === 'open' && tile.idea.primary.action.surface.kind === 'news_list') {
      setNewsListError(null);
      void listTrendArticles(tile.idea.entity.id).then((articles) => {
        setNewsList({ company: tile.idea.entity.name, articles });
      }).catch((newsError: unknown) => setNewsListError(errorMessage(newsError)));
      return;
    }
    if (tile.idea.primary.action.kind === 'open' && tile.idea.primary.action.surface.kind === 'coverage') {
      setWhyIdeaId(tile.idea.id);
      return;
    }
    if (tile.idea.primary.action.kind === 'ask') {
      void submit(undefined, tile.idea.primary.action.text);
      return;
    }
    void submit(undefined, `Show what exists for ${tile.idea.entity.name} and suggest the next useful check.`);
  }

  function openIdeaThread(tile: GuidedStartModel['ideas']['ideas'][number]) {
    if (tile.kind !== 'idea') return;
    if (tile.idea.primary.action.kind === 'open' && tile.idea.primary.action.surface.kind === 'coverage') {
      void submit(undefined, `Show what exists for ${tile.idea.entity.name} and suggest the next useful check.`);
      return;
    }
    runBackendIdea(tile);
  }

  function navigateIdeaGrid(event: ReactKeyboardEvent<HTMLElement>) {
    const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('.company-idea-primary, button.company-idea-card.floor'));
    const current = buttons.findIndex((button) => button === document.activeElement);
    if (event.key === '?' && current >= 0) {
      const ideaId = buttons[current].closest<HTMLElement>('[data-idea-id]')?.dataset.ideaId;
      if (ideaId) {
        event.preventDefault();
        setWhyIdeaId(ideaId);
      }
      return;
    }
    const delta = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : event.key === 'ArrowUp' ? -3 : event.key === 'ArrowDown' ? 3 : 0;
    if (!delta || current < 0) return;
    event.preventDefault();
    buttons[Math.max(0, Math.min(buttons.length - 1, current + delta))]?.focus();
  }

  return (
    <div className="start-screen">
      <div className="start-content">
        <header className="guided-start-heading">
          <h1>What should {PRODUCT_NAME} check?</h1>
          <p>{statusText}</p>
        </header>
        {scopedEntityId && <div className="guided-start-notice" role="status">Showing related companies from local relationships and sector evidence.</div>}
        {startModel?.notice && !ideasOff && <div className="guided-start-notice" role="status"><span>{startModel.notice.text}</span><button type="button" onClick={onOpenSources}>Review sources</button><button type="button" aria-label="Dismiss notice for seven days" onClick={() => { void dismissStartNotice(startModel.notice!.dismissKey).then(() => getStartModel(ideaPage, scopedEntityId, visitStartedAt.current)).then(setStartModel); }}><X /></button></div>}
        <div className="start-composer-wrap">
        {mentionContext && <CompanyMentionPicker query={mentionContext.query} onSelect={insertMention} />}
        <form className="start-composer" onSubmit={(event) => void submit(event)}>
          <textarea
            ref={textareaRef}
            autoFocus
            rows={3}
            value={input}
            onChange={(event) => setInput(event.target.value)}
            onKeyDown={onKeyDown}
            onPaste={onPaste}
            placeholder={loading ? `Opening ${PRODUCT_NAME}…` : startModel?.composerPlaceholder ?? 'Ask about a company, paste figures to check, or type @ to pick a company…'}
            aria-label="Start a new thread"
            disabled={loading || submitting}
          />
          {pastedGrid && <div className="start-paste-token" role="status"><FileSpreadsheet /><strong>Pasted table · {pastedGrid.columns} columns × {pastedGrid.rows} rows</strong><span>Check these figures</span><button type="button" aria-label="Remove pasted table" onClick={() => setPastedGrid(null)}><X /></button></div>}
          {attachments.length > 0 && (
            <div className="start-attachments" aria-label="Attached files">
              {attachments.map((file) => (
                <span className="start-attachment" key={`${file.name}:${file.size}`}>
                  {file.name.toLowerCase().endsWith('.pdf') ? <FileText /> : <FileSpreadsheet />}
                  <span><strong>{file.name}</strong><small>{formatFileSize(file.size)}</small></span>
                  <button
                    type="button"
                    aria-label={`Remove ${file.name}`}
                    disabled={submitting}
                    onClick={() => setAttachments((current) => current.filter((item) => item !== file))}
                  >
                    <X />
                  </button>
                </span>
              ))}
            </div>
          )}
          {attachmentError && <p className="start-attachment-error" role="alert">{attachmentError}</p>}
          <div className="start-composer-footer">
            <input
              ref={fileInputRef}
              type="file"
              accept=".pdf,.xlsx,application/pdf,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
              multiple
              tabIndex={-1}
              onChange={(event) => {
                addAttachments(event.target.files);
                event.currentTarget.value = '';
              }}
            />
            <button
              className="start-tool-button"
              type="button"
              disabled={loading || submitting}
              onClick={() => fileInputRef.current?.click()}
            >
              <Paperclip /> Attach
            </button>
            <button className={moreWaysOpen ? 'start-tool-button active' : 'start-tool-button'} type="button" aria-expanded={moreWaysOpen} onClick={() => setMoreWaysOpen((open) => !open)}><Plus /> More ways</button>
            <button className="start-model-chip" type="button" onClick={onOpenModel}><span className={inference.state === 'ready' ? 'ready' : undefined} />{inference.model ?? 'Set up model'}</button>
            <span>
              {submitting
                ? 'Preparing thread and attachments…'
                : <><kbd>Enter</kbd> start <kbd>Shift Enter</kbd> new line</>}
            </span>
            <button
              className="start-send"
              type="submit"
              aria-label="Start thread"
              disabled={(!input.trim() && attachments.length === 0 && !pastedGrid && threadKind !== 'surveillance') || loading || submitting}
            >
              <ArrowRight />
            </button>
          </div>
        </form>
        </div>
        {attachmentChoice && <div className="attachment-intent-chooser" role="dialog" aria-label="Choose what to do with attachments"><strong>What should {PRODUCT_NAME} do with these files?</strong>{[
          'Summarise these files', 'Check the figures in these files', 'Ask a question about them',
        ].map((choice) => <button type="button" key={choice} onClick={() => void submit(undefined, choice)}>{choice}<ArrowRight /></button>)}</div>}
        {moreWaysOpen && <section className="start-more-ways" aria-label="More ways to start">
          <div className="start-more-actions">
            <button type="button" onClick={() => textareaRef.current?.focus()}><FileSpreadsheet /><span><strong>Paste figures</strong><small>Check a table</small></span></button>
            <button type="button" onClick={() => setWatchlistOpen(true)}><Plus /><span><strong>Add companies</strong><small>No workbook needed</small></span></button>
            <button type="button" onClick={() => onOpenReport(null)}><FileText /><span><strong>Create a report</strong><small>Choose depth and format</small></span></button>
            <button type="button" onClick={() => { setDeepResearch(true); setInput('Research this market: '); textareaRef.current?.focus(); }}><Globe2 /><span><strong>Research a market</strong><small>Use public sources</small></span></button>
            {!startModel?.sample.active && <button type="button" onClick={onOpenSample}><Sparkles /><span><strong>Explore the sample</strong><small>Fictional data</small></span></button>}
            <button type="button" onClick={() => fileInputRef.current?.click()}><Paperclip /><span><strong>Attach files</strong><small>PDF or workbook</small></span></button>
          </div>
          <div className="start-mode-options" role="group" aria-label="Analysis mode">
            {([['view', 'Question'], ['surveillance', 'Surveillance'], ['review', 'Review']] as const).map(([kind, label]) => <button type="button" key={kind} className={threadKind === kind ? 'active' : undefined} onClick={() => setThreadKind(kind)}>{label}</button>)}
            <button type="button" className={deepResearch ? 'active' : undefined} aria-pressed={deepResearch} onClick={() => setDeepResearch((value) => !value)}>Deep research</button>
            <button type="button" onClick={onOpenGuide}><HelpCircle /> Guide</button>
          </div>
          <button className="availability-strip" type="button" onClick={onOpenSources} aria-label={`${PRODUCT_NAME} can reach`}>
            <span><Database /><strong>Local</strong><small>{startModel ? `${startModel.availability.entityCount} companies · ${startModel.availability.factCount} facts · ${startModel.availability.documentCount} documents` : 'Local workspace'}</small></span>
            <span><Globe2 /><strong>Public</strong><small>{startModel?.availability.offline ? 'Cached only · offline' : 'Configured sources'}</small></span>
            <span><Sparkles /><strong>Model</strong><small>{inference.state === 'ready' ? inference.model ?? 'Ready' : 'Needs setup'}</small></span>
          </button>
        </section>}
        {watchlistOpen && <section className="start-watchlist" role="dialog" aria-label="Watchlist"><header><div><strong>Watchlist</strong><small>One company per line. Saving does not wait for identity matching.</small></div><button type="button" aria-label="Close watchlist" onClick={() => setWatchlistOpen(false)}><X /></button></header><textarea value={watchlistText} onChange={(event) => setWatchlistText(event.target.value)} rows={5} placeholder={'Al Noor Cement\nGulf Bulk Logistics\nNajd Retail'} /><footer><button type="button" onClick={() => setWatchlistOpen(false)}>Cancel</button><button type="button" disabled={submitting || !watchlistText.trim()} onClick={() => void saveWatchlist()}>Save companies</button></footer></section>}
        {startModel?.resume && <button className="start-resume" type="button" onClick={() => onResume(startModel.resume!.threadId)}><span><small>Continue</small><strong>{startModel.resume.title}</strong><em>{startModel.resume.openItems}</em></span><ArrowRight /></button>}
        <section
          className="start-company-ideas"
          aria-label="Companies to look at"
          onPointerEnter={() => { ideasInteracting.current = true; }}
          onPointerLeave={() => { ideasInteracting.current = false; }}
          onFocusCapture={() => { ideasInteracting.current = true; }}
          onKeyDownCapture={navigateIdeaGrid}
          onBlurCapture={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget as Node | null)) ideasInteracting.current = false;
          }}
        >
          {ideasOff ? <button className="ideas-off-row" type="button" onClick={() => { void setIdeasEnabled(true).then(() => getStartModel(0, scopedEntityId, visitStartedAt.current)).then((model) => { setStartModel(model); setIdeaPage(0); }); }}>Ideas are off <span>Turn on</span></button> : <>
          <header><div><strong>Companies to look at</strong><small>{ideaMixSubtitle}</small></div><div>{newIdeasAvailable && <button type="button" onClick={() => { void getStartModel(0, null, visitStartedAt.current).then((model) => { setStartModel(model); setIdeaPage(0); setNewIdeasAvailable(false); }); }}>New ideas available</button>}<button type="button" onClick={() => setWhyIdeaId(whyIdeaId === '__section' ? null : '__section')}>Why these?</button></div></header>
          {whyIdeaId === '__section' && <div className="idea-why-section">Ideas use fresh local evidence and cached trend snapshots. Your history and scores stay on this device.{startModel?.ideas.sourcesAsOf.length ? ` Sources: ${startModel.ideas.sourcesAsOf.map((source) => source.source).join(', ')}.` : ''}<button type="button" onClick={onOpenIdeasSettings}>Settings</button></div>}
          <div className="company-idea-grid">
            {backendIdeas.length > 0 ? backendIdeas.map((tile) => tile.kind === 'idea' ? <article className="company-idea-card" data-idea-id={tile.idea.id} key={tile.idea.id}>
              <button className="company-idea-primary" type="button" onClick={() => runBackendIdea(tile)}><span><strong>{tile.idea.entity.name}</strong><small>{tile.idea.entity.sector ?? tile.idea.entity.symbol ?? 'Company'}</small></span><p>{tile.idea.reason.map((part) => part.kind === 'text' ? part.text : part.name).join(' ')}</p><footer><em>{tile.idea.badge.replaceAll('_', ' ')}</em><b>{tile.idea.primary.label} <ArrowRight /></b></footer></button>
              <button className="company-idea-menu" type="button" aria-label={`Why ${tile.idea.entity.name}`} onClick={() => { setWhyIdeaId(whyIdeaId === tile.idea.id ? null : tile.idea.id); void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'why_opened').catch(() => undefined); }}>•••</button>
              {whyIdeaId === tile.idea.id && <div className="company-idea-why">{tile.idea.why.map((reason) => <p key={`${reason.family}:${reason.asOf}`}><strong>{reason.family}</strong>{reason.text}<small>{reason.source} · {new Date(reason.asOf * 1000).toLocaleDateString()}{reason.private ? ' · stays on this device' : ''}</small></p>)}<div><button type="button" onClick={() => { void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'dismissed').then(() => getStartModel(ideaPage, scopedEntityId, visitStartedAt.current).then(setStartModel)); setWhyIdeaId(null); }}>Not interested</button><button type="button" onClick={() => openIdeaThread(tile)}>Open in a new thread</button><button type="button" onClick={() => { void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'followed').then(() => getStartModel(ideaPage, scopedEntityId, visitStartedAt.current).then(setStartModel)); setWhyIdeaId(null); }}>Add to companies I follow</button></div></div>}
            </article> : <button className="company-idea-card floor" type="button" key={tile.kind} onClick={() => runBackendIdea(tile)}><span><strong>{tile.action.label}</strong><small>Ready</small></span><p>{tile.action.detail}</p><footer><em>Ready</em><b>Open <ArrowRight /></b></footer></button>) : fallbackIdeas.map(([id, name, sector, reason, badge]) => <button className="company-idea-card floor" type="button" key={id} onClick={() => runFallbackIdea(id, name)}><span><strong>{name}</strong><small>{sector}</small></span><p>{reason}</p><footer><em>{badge}</em><b>Open <ArrowRight /></b></footer></button>)}
          </div>
          {startModel?.ideas.hasMore && <button className="more-ideas" type="button" onClick={() => { setIdeaPage((page) => Math.min(2, page + 1)); void startIdeaTrendRefresh(false).catch(() => undefined); }}>More ideas <ArrowRight /></button>}
          {startModel && !startModel.ideas.hasMore && ideaPage > 0 && <span className="more-ideas done">That's all for now</span>}
          </>}
        </section>
        {newsListError && <p className="start-attachment-error" role="alert">{newsListError}</p>}
        {newsList && <section className="trend-news-list" role="dialog" aria-label={`News for ${newsList.company}`}><header><div><small>Cached public news</small><strong>{newsList.company}</strong></div><button type="button" aria-label="Close news list" onClick={() => setNewsList(null)}><X /></button></header><ol>{newsList.articles.map((article) => <li key={`${article.snapshotSha256}:${article.url}`}><button type="button" onClick={() => void openUrl(article.url)}><strong>{article.title}</strong><span>{[article.domain, article.sourceCountry, article.publishedAt ? new Date(article.publishedAt * 1000).toLocaleDateString() : null].filter(Boolean).join(' · ')}</span></button></li>)}</ol><footer>Article discovery: GDELT DOC 2.0 · cached snapshot {newsList.articles[0]?.snapshotSha256.slice(0, 10) ?? 'unavailable'}</footer></section>}
      </div>
    </div>
  );
}

function formatFileSize(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function reportDocumentRequest(request: StartReportRequest, sample: boolean): DocumentRequestInput {
  return {
    template: request.template,
    scope: { kind: 'thread' },
    depth: request.depth,
    formats: [request.format],
    options: {
      paper: request.paper,
      language: request.language,
      deckTheme: 'light',
      classification: sample ? 'SAMPLE — FICTIONAL DATA' : request.classification,
      includeAppendix: true,
      sample,
      depth: request.depth,
      entityId: request.entityId,
      peers: request.peerIds,
      periodStart: request.periodStart,
      periodEnd: request.periodEnd,
    },
    improveWording: request.improveWording,
  };
}

function kindLabel(kind: ThreadKind) {
  return {
    surveillance: 'Surveillance thread',
    terminal: 'Command thread',
    view: 'Exploratory view',
    review: 'Document review',
  }[kind];
}

function CatalogueRoutePanel({ view, onSelect, onFetch, onExplore }: {
  view: CatalogueRouteView;
  onSelect: (hit: CatalogueSearchHit) => void;
  onFetch: (hit: CatalogueSearchHit) => void;
  onExplore: () => void;
}) {
  if (view.kind === 'coverage') {
    return <CoverageCard card={view.card} onDataset={onSelect} onFetch={onFetch} onOpenGroup={onExplore} onChartable={onExplore} />;
  }
  if (view.kind === 'choice') {
    return <article className="catalogue-choice-card"><span className="eyebrow">Choose a dataset</span><h3>Several official datasets match</h3><p>Choose by publisher, cadence, and update date. No model is needed.</p><div>{view.hits.map(hit => <button type="button" key={hit.dataset.datasetId} onClick={() => onSelect(hit)}><span><strong>{hit.dataset.titleEn ?? hit.dataset.titleAr ?? hit.dataset.nativeId}</strong><small>{hit.publisherChain} · {hit.dataset.frequency} · {hit.dataset.updatedAt ? `updated ${hit.dataset.updatedAt}` : 'update not stated'}</small></span><span className={`coverage-level ${hit.dataset.level}`}>{hit.dataset.level.toUpperCase()}</span></button>)}</div><button type="button" className="quiet-button" onClick={onExplore}>Explore all Saudi data</button></article>;
  }
  if (view.answer) {
    return <DatasetAnswerCard answer={view.answer} onAddToReport={() => void saveDatasetAppendix(view.answer!)} onPinRefresh={() => void pinDataset(view.answer!.dataset.datasetId).then(() => onFetch(view.hit))} onSuggestMapping={() => void suggestDatasetMapping(view.answer!.dataset.datasetId)} />;
  }
  const dataset = view.hit.dataset;
  return <article className="dataset-available-card" dir="auto"><header><div><span className="eyebrow">Official dataset available</span><h3>{dataset.titleEn ?? dataset.titleAr ?? dataset.nativeId}</h3><p>{view.hit.publisherChain}</p></div><span className={`coverage-level ${dataset.level}`}>{dataset.access === 'import_only' ? 'Import only' : 'Available'}</span></header><dl><div><dt>Frequency</dt><dd>{dataset.frequency}</dd></div><div><dt>Updated</dt><dd>{dataset.updatedAt ?? 'Not stated'}</dd></div><div><dt>Licence</dt><dd>{dataset.licence ?? 'Not stated'}</dd></div></dl>{view.outcome?.state === 'blocked' && <div className="catalogue-blocked"><WifiOff /><div><strong>{view.outcome.reason.replaceAll('_', ' ')}</strong><p>{view.outcome.importHint.message}</p></div></div>}{view.outcome?.state === 'needsChoice' && <p>{view.outcome.resources.length} downloadable resources are available. Open Explore to choose one.</p>}{view.outcome?.state === 'notTabular' && <p>{view.outcome.libraryDocumentId ? 'This PDF is now searchable in the document library.' : 'This official resource is not a tabular dataset.'}</p>}<footer>{view.outcome?.state !== 'notTabular' && <button type="button" className="primary-button" onClick={() => onFetch(view.hit)}><Download /> Fetch dataset</button>}<button type="button" className="quiet-button" onClick={onExplore}>{view.outcome?.state === 'notTabular' ? 'Open Data Library' : dataset.access === 'import_only' || view.outcome?.state === 'blocked' ? 'Import a file' : 'Open in Explore'}</button></footer></article>;
}

async function saveDatasetAppendix(answer: DatasetAnswer) {
  const fileName = answer.dataset.nativeId.replace(/[^\p{L}\p{N}._-]+/gu, '-').replace(/^-+|-+$/g, '') || 'dataset';
  const path = await save({ defaultPath: `${fileName}-data-appendix.json`, filters: [{ name: 'Data appendix', extensions: ['json'] }] });
  if (path) await exportDatasetAppendix(answer.dataset.datasetId, path);
}

function optimisticUserMessage(threadId: string, content: string): ThreadMessage {
  return {
    id: crypto.randomUUID(),
    threadId,
    role: 'user',
    content,
    grounding: null,
    followUps: [],
    viaFollowUp: false,
    createdAt: new Date().toISOString(),
  };
}

function compactHealth(value: string) {
  if (value.startsWith('ready')) return 'Local index ready';
  if (value.startsWith('Browser')) return 'Browser preview';
  if (value.startsWith('unavailable')) return 'Workspace unavailable';
  return 'Checking services';
}

function sortThreads(a: ThreadSummary, b: ThreadSummary) {
  if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
  return b.updated_at.localeCompare(a.updated_at) || a.id.localeCompare(b.id);
}

function errorMessage(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}

function afterNextPaint() {
  return new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  });
}
