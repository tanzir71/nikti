import { Activity as ActivitySheet } from '@/modules/workflows/activity';
import { Dialog, IconButton } from '@/ui';
import { Pilot } from '@/modules/pilot/panel';
import { Calls } from '@/modules/calls/calls';
import type { SettingsTab } from '@/app/navigation';
import { DeviceSettings } from '@/modules/settings/settings';
import { Graph } from '@/modules/graph/graph';
import { Builder } from '@/modules/workflows/builder';
import type { Seed as WorkflowSeed } from '@/modules/workflows/model';
import { Reports, verifyBundle } from '@/modules/reports/reports';
import { Library } from '@/modules/library/library';
import type { DocumentTarget, OpenDocument } from '@/modules/library/reader-target';
import { Watchlist } from '@/modules/watchlist/watchlist';
import { CompanyPage } from '@/modules/company/company';
import { Claims } from '@/modules/claims/claims';
import { ExplainDialog } from '@/modules/claims/explain';
import { desktop as invoke } from '@/lib/ipc';
import { Sidebar, type Page } from './sidebar';
import { TopBar } from './top-bar';
import { ThreadDirectory } from './sections';
import { useTheme } from './theme';
import { WorkspaceEntry } from './workspace-entry';
import { useWorkspaceStartup } from './use-workspace-startup';
import { useSidebarLayout } from './use-sidebar-layout';
import { useDeskData, elapsed } from '@/modules/desk/data';
import { errorMessage } from '@/lib/error-message';
import { PRODUCT_NAME, appEvent } from '@/brand';
import { CircleAlert, Database, HelpCircle, PanelLeftClose, PanelLeftOpen, Plus, Search, Settings2, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ActionOutcome, ArtifactSummary, CatalogueSearchHit, CatalogueDataset, DatasetAnswer, EdgeReviewOutcome, EgressSummary, Finding, FetchReport, FollowUpAction, InferenceStatus, ModelEdgeReview, PersistedRun, PinnedViewRefresh, PromptViewPlan, PromotedView, ResearchCompany, SkillManifest, SkillPlan, Surface, TerminalBlock, ThreadKind, ThreadMessage, ThreadSummary, WorkspaceState } from '@contracts/index';
import { ReindexStrip } from '@/components/reindex-strip';
import { InferenceStrip } from '@/components/inference-strip';
import { LlmConfigurationDialog } from '@/components/dialogs/llm-configuration-dialog';
import { IdeasSettingsDialog } from '@/components/dialogs/ideas-settings-dialog';
import { CommandPalette } from '@/components/palette/command-palette';
import { PeerPickerDialog } from '@/components/threads/peer-picker-dialog';
import { SkillCatalogueDialog } from '@/components/skills/skill-catalogue-dialog';
import { SkillPlanConfirmation as SkillPlanDialog } from '@/components/skills/skill-plan-confirmation';
import { CreateReportDialog, type StartReportRequest } from '@/components/documents/create-report-dialog';
import { OnboardingDialog } from '@/features/onboarding/onboarding-dialog';
import { QuickCheckReminder } from '@/features/onboarding/quick-check-reminder';
import { quickCheckIssue } from '@/features/onboarding/quick-checks';
import { useReadiness } from '@/features/readiness/readiness-provider';
import { createThread, createThreadDocumentReport, cancelThreadMessage, dismissFinding, deleteThread, executeSkill, getEgressSummary, getInferenceStatus, getFetchReport, getDatasetAnswer, getLatestRun, importThreadPdf, importPastedTable, importPortfolioWorkbook, isDesktopRuntime, listThreads, listArtifacts, listFindings, listModelEdgeReviews, listPromotedViews, listTerminalBlocks, listThreadMessages, routeInput, fetchDataset, fetchOpenData, executeTerminalCommand, planSkill, planThreadDocument, planWorkspaceDocument, runPreflight, runDetection, replayPinnedRun, saveReportExport, saveEgressLog, pinTerminalBlock, promoteTerminalBlock, resetSampleWorkspace, reviewModelEdge, refreshPinnedThread, refreshInferenceStatus, quickInferenceStatus, setThreadPinned, sendThreadMessage, retryThreadMessage, switchWorkspace, type DocumentRequestInput } from '@/lib/ipc';
import { extractPdfText } from '@/lib/pdf';
import { type PastedGrid } from '@/lib/paste';
import { useUiStore } from '@/store/ui-store';
import { SourcesView } from '@/views/sources-view';
import { useTurnActivity } from '@/modules/threads/use-turn-activity';
import { StartScreen } from '@/modules/desk/start-screen';
import { type CatalogueRouteView, ThreadWorkspace } from '@/modules/threads/thread-workspace';

export function quickThreadTitle(prompt: string) {
  const normalized = prompt.trim().replace(/\s+/gu, ' ');
  if (normalized.length <= 72) return normalized;
  return `${normalized.slice(0, 69).trimEnd()}...`;
}

export function AppShell() {
  useTheme();
  return (
    <WorkspaceEntry>
      {(workspace, enter) => <WorkspaceShell workspace={workspace} enter={enter} />}
    </WorkspaceEntry>
  );
}

function WorkspaceShell({ workspace, enter }: {
  workspace: WorkspaceState;
  enter: (next: WorkspaceState) => void;
}) {
  const [inferenceNotice, setInferenceNotice] = useState<string | null>(null);
  const [egressSummary, setEgressSummary] = useState<EgressSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [llmDialogOpen, setLlmDialogOpen] = useState(false);
  const [ideasSettingsOpen, setIdeasSettingsOpen] = useState(false);
  const [ideasSettingsRevision, setIdeasSettingsRevision] = useState(0);
  const [companyId, setCompanyId] = useState<string | null>(null);
  const [explainId, setExplainId] = useState<string | import('@contracts/index').Citation | null>(null);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [guideDialogOpen, setGuideDialogOpen] = useState(false);
  const [guidedSurface, setGuidedSurface] = useState<Surface | null>(null);
  const [peerUnlock, setPeerUnlock] = useState<{
    threadId: string;
    entityId: string;
    action: FollowUpAction;
    label: string;
  } | null>(null);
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
  const [reportId, setReportId] = useState<string | null>(null);
  useEffect(() => setReportId(null), [workspace.id]);
  const [section, setSection] = useState<Page | null>(null);
  const [settingsRequest, setSettingsRequest] = useState<{ tab: SettingsTab }>();
  const [filingSearch, setFilingSearch] = useState<{ threadId: string; documents: Set<string> }>();
  const storeThread = useUiStore((state) => state.setSelectedThreadId);
  const setSelectedThreadId = useCallback((id: string | null) => {
    setCompanyId(null);
    setSection(null);
    setFilingSearch(undefined);
    setSourcesOpen(false);
    storeThread(id);
  }, [storeThread]);
  const { threads, setThreads, reindex, health, inference, setInference, loading } =
    useWorkspaceStartup(setSelectedThreadId, setError);
  const desk = useDeskData(workspace.id, !loading && !workspaceSwitching);
  const [callId, setCallId] = useState('');
  const [draftCall, setDraftCall] = useState(false);
  const [draftCompany, setDraftCompany] = useState<string>();
  const [libraryDocument, setLibraryDocument] = useState<DocumentTarget>();
  const [claimId, setClaimId] = useState<string>();
  const [deskReview, setDeskReview] = useState<import('@/modules/desk/data').DeskReview>();
  const [linkError, setLinkError] = useState('');
  useEffect(() => {
    const failed = (event: Event) => setLinkError(String((event as CustomEvent).detail));
    window.addEventListener(appEvent('link-error'), failed);
    return () => window.removeEventListener(appEvent('link-error'), failed);
  }, []);
  const [activityOpen, setActivityOpen] = useState(false);
  const closeActivity = useCallback(() => setActivityOpen(false), []);
  const navigate = useCallback((page: Page) => {
    if (page === 'Activity') {setActivityOpen(true);return;}
    setCompanyId(null);
    setClaimId(undefined);
    setDeskReview(undefined);
    if (page === 'Desk') {
      setSelectedThreadId(null);
      setGuidedSurface(null);
      desk.refresh();
      return;
    }
    setSourcesOpen(false);
    setCallId('');
    setDraftCall(false);
    setDraftCompany(undefined);
    setLibraryDocument(undefined);
    setFilingSearch(undefined);
    setSettingsRequest(undefined);
    setSection(page);
  }, [desk.refresh, setSelectedThreadId]);
  const openSettings = useCallback((tab: SettingsTab) => {
    navigate('Settings');
    setSettingsRequest({ tab });
  }, [navigate]);
  const openLibraryDocument: OpenDocument = (id, page, record, mark) => {
    navigate('Library');
    setLibraryDocument({ id, page, record, mark });
  };
  const openReviewThread = (thread: ThreadSummary) => {
    setThreads(current => [thread, ...current.filter(item => item.id !== thread.id)]);
    setSelectedThreadId(thread.id);
  };
  const openTrackedClaim = (id: string) => {
    navigate('Claims');
    setClaimId(id);
  };
  const reviewMatch = (id: string) => { navigate('Graph'); setCompanyId(id); };
  const openCall=(id:string)=>{navigate('Calls');setCallId(id);};
  const [workflowSeed, setWorkflowSeed] = useState<WorkflowSeed>({});
  useEffect(() => {
    const open = (event: Event) => {
      setWorkflowSeed((event as CustomEvent<WorkflowSeed>).detail);
      navigate('Workflows');
    };
    window.addEventListener('workflow-open', open);
    return () => window.removeEventListener('workflow-open', open);
  }, [navigate]);
  useEffect(() => setWorkflowSeed({}), [workspace.id]);
  const sidebarCollapsed = useUiStore((state) => state.sidebarCollapsed);
  const setSidebarCollapsed = useUiStore((state) => state.setSidebarCollapsed);
  const sidebarLayout = useSidebarLayout(sidebarCollapsed, setSidebarCollapsed);
  const evidenceOpen = useUiStore((state) => state.evidenceOpen);
  const setEvidenceOpen = useUiStore((state) => state.setEvidenceOpen);
  const paletteOpen = useUiStore((state) => state.paletteOpen);
  const setPaletteOpen = useUiStore((state) => state.setPaletteOpen);
  const startNewThread = useCallback(() => {
    setPaletteOpen(false);
    navigate('Desk');
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>('.desk-composer textarea')?.focus());
  }, [navigate, setPaletteOpen]);
  const evidenceSelection = useUiStore((state) => state.evidenceSelection);
  const setEvidenceSelection = useUiStore((state) => state.setEvidenceSelection);
  const setWorkbenchSegment = useUiStore((state) => state.setWorkbenchSegment);
  const quickChecksEnabled = useUiStore((state) => state.quickChecksEnabled);
  const { snapshot: readiness, refresh: refreshReadiness } = useReadiness();

  const selectedThread = useMemo(
    () => threads.find((thread) => thread.id === selectedThreadId) ?? null,
    [selectedThreadId, threads],
  );
  useEffect(() => {
    if (selectedThreadId && !respondingThreads[selectedThreadId]) desk.refresh();
  }, [selectedThreadId, respondingThreads, desk.refresh]);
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
    if (!quickChecksEnabled || loading || onboardingOpen || workspace.id === 'sample' || !isDesktopRuntime()) return;
    const checkWhenVisible = () => {
      if (document.visibilityState === 'visible') void runQuickChecks();
    };
    const interval = window.setInterval(checkWhenVisible, 60_000);
    document.addEventListener('visibilitychange', checkWhenVisible);
    return () => {
      window.clearInterval(interval);
      document.removeEventListener('visibilitychange', checkWhenVisible);
    };
  }, [loading, quickChecksEnabled, runQuickChecks, onboardingOpen, workspace.id]);

  useEffect(() => {
    if (!currentQuickCheck || currentQuickCheck.key !== dismissedQuickCheck) {
      setDismissedQuickCheck(null);
    }
  }, [currentQuickCheck, dismissedQuickCheck]);

  const activity = useTurnActivity(setError);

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
      if (event.defaultPrevented || event.isComposing || document.querySelector('dialog[open]')) return;
      const target = event.target;
      const isTyping =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        (target instanceof HTMLElement && target.isContentEditable);
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen(true);
      } else if (
        (event.metaKey || event.ctrlKey) &&
        event.shiftKey &&
        event.key.toLowerCase() === 'n'
      ) {
        event.preventDefault();
        if (!event.repeat) startNewThread();
      } else if (
        (event.metaKey || event.ctrlKey) &&
        (event.key === '\\' || event.key.toLowerCase() === 'e')
      ) {
        event.preventDefault();
        setEvidenceOpen(!evidenceOpen);
      } else if (!event.metaKey && !event.ctrlKey && !isTyping && ['j', 'k'].includes(event.key) && threads.length > 0) {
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
    startNewThread,
    setSelectedThreadId,
    threads,
  ]);

  function openCompany(id: string) {
    navigate('Watchlist');
    setCompanyId(id);
  }

  async function getSweepThread() {
    const existing = threads.find(t => t.kind === 'surveillance' && t.scope === 'Watchlist');
    if (existing) return existing.id;
    const created = await createThread({ title: 'Watchlist sweep', scope: 'Watchlist', kind: 'surveillance', period: null });
    setThreads(items => [created, ...items]);
    return created.id;
  }

  async function planQuestion(question: string) {
    let thread = threads.find(t => t.scope === 'Call plan' && t.kind === 'review');
    if (!thread) {
      const created = await createThread({ title: 'Open questions', scope: 'Call plan', kind: 'review', period: null });
      setThreads(items => [created, ...items]);
      thread = created;
    }
    await invoke('add_call_question', { threadId: thread.id, question });
  }

  async function prepareCommand(command: string) {
    try {
      let thread = selectedThread;
      if (!thread) {
        const created = await createThread({ title: command, scope: 'Terminal', period: null, kind: 'terminal' });
        setThreads(items => [created, ...items]);
        thread = created;
      }
      setSelectedThreadId(thread.id);
      setSourceQuestionDraft({ threadId: thread.id, prompt: command + ' ' });
    } catch (error) {
      setError(errorMessage(error));
    }
  }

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
        setReportId(artifact.id);
        navigate('Reports');
      }
    } catch (reportError) {
      setError(errorMessage(reportError));
    }
  }

  async function handleSwitchWorkspace(id: 'primary' | 'sample') {
    if (workspaceSwitching) return;
    setWorkspaceSwitching(true);
    try {
      setError(null);
      const nextWorkspace = await switchWorkspace(id);
      enter(nextWorkspace);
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
      enter(nextWorkspace);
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
    if (/^verify(?:\s+bundle)?$/i.test(input.trim())) {
      const message = await verifyBundle();
      if (message) setExportNotices(current => ({ ...current, [threadId]: message }));
      return;
    }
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
    activity.begin(optimistic);
    setThreadMessages((current) => ({
      ...current,
      [threadId]: [...(current[threadId] ?? []), optimistic],
    }));
    setRespondingThreads((current) => ({ ...current, [threadId]: true }));
    try {
      const report = routed.mode === 'research' && workspace.id !== 'sample' && !routed.frame.sources.includes('saudi_pack') ? await fetchOpenData(optimistic.id, routed.frame, false).catch(
        (fetchError: unknown): FetchReport => ({
          frame: routed.frame,
          receipts: [{ source: 'local', status: 'failed', rows: 0, asOf: null, message: errorMessage(fetchError), licence: '', attribution: '' }],
          nextActions: routed.frame.entities.length > 0 ? [] : [{ action: 'rephrase', suggestion: 'Choose an entity, metric, and period' }],
          offline: false,
        }),
      ) : null;
      if(report)setFetchReports(current=>({...current,[optimistic.id]:report}));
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
      activity.finish(optimistic);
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
        activity.stopping(threadId);
      }
    } catch (cancelError) {
      setError(errorMessage(cancelError));
    }
  }

  async function handleRetryMessage(message: ThreadMessage) {
    if (!selectedThread || message.role !== 'user') return;
    const threadId = selectedThread.id;
    activity.begin(message);
    setRespondingThreads((current) => ({ ...current, [threadId]: true }));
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
      activity.finish(message);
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

  const page: Page = sourcesOpen ? 'Library' : section ?? (selectedThread ? 'Threads' : 'Desk');
  const notices = desk.data?.changes.length ?? 0;
  const meta = page === 'Desk' ? [
    new Date().toLocaleDateString('en-GB', { weekday: 'short', day: 'numeric', month: 'short' }).replace(',', ''),
    desk.data ? desk.data.lastOpen ? lastVisit(desk.data.lastOpen) : 'First visit' : null,
  ].filter(Boolean).join(' · ') : page === 'Threads' ? `${threads.length} threads` : 'On this device';
  const openActivity = () => navigate('Activity');
  const openSources = () => setSourcesOpen(true);
  const createReport = () => setGuidedSurface({ kind: 'create_report', entityId: null });

  const workspaceNotices = (
    <div className="workspace-notices">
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
          <IconButton label="Dismiss error" onClick={() => setError(null)}>
            <X />
          </IconButton>
        </div>
      )}
    </div>
  );

  return (
    <div className="app-shell">
      <Pilot key={workspace.id} openDocument={openLibraryDocument} refresh={desk.refresh} settings={() => openSettings('Pilot')}/>
      <Sidebar
        sample={workspace.id === 'sample' ? {
          busy: workspaceSwitching,
          reset: handleResetSampleWorkspace,
          leave: () => handleSwitchWorkspace('primary'),
        } : undefined}
        page={page} {...sidebarLayout}
        onFind={() => setPaletteOpen(true)}
        onNew={startNewThread}
        onModel={() => setLlmDialogOpen(true)} onSources={openSources} onNavigate={navigate}
        threads={threads} selected={selectedThreadId} onSelect={setSelectedThreadId}
        onPin={handlePin} onDelete={handleDeleteThread} data={desk.data}
        inference={inference} health={compactHealth(health)}
        running={Object.values(respondingThreads).filter(Boolean).length + Number(detectionRunning) + Number(replayRunning)}
      />
      <main className="main-surface">
        {!sourcesOpen && (section==='Threads'||(!section&&!selectedThread)) && <TopBar title={page} meta={meta} onActivity={openActivity} notices={notices} />}
        {sourcesOpen || section === 'Library' ? (
          <Library
            onThread={openReviewThread}
            initialDocument={sourcesOpen ? undefined : libraryDocument}
            filingSearch={!sourcesOpen && filingSearch ? {
              documents: filingSearch.documents,
              returnToThread: () => setSelectedThreadId(filingSearch.threadId),
            } : undefined}
            freshness={desk.data?.freshness} key={workspace.id + String(sourcesOpen)} sample={workspace.id === 'sample'} sources={sourcesOpen}
            onActivity={openActivity} notices={notices} onRefresh={desk.refresh} onPlan={planQuestion}>
            <SourcesView onClose={() => { if (sourcesOpen) setSourcesOpen(false); else navigate('Desk'); }}
              onUseSource={selection => void handleUseSource(selection)} />
          </Library>
        ) : section === 'Calls' ? (
          <Calls key={workspace.id+callId} onSettings={openSettings} initial={callId} draft={draftCall} company={draftCompany} notices={notices} data={desk.data} model={inference.model} onActivity={openActivity} onRefresh={desk.refresh}/>
        ) : section === 'Settings' ? (
          <DeviceSettings key={workspace.id} request={settingsRequest} notices={notices} sample={workspace.id==='sample'} onActivity={openActivity}
            inference={inference} showModel={()=>setLlmDialogOpen(true)} showSetup={()=>setOnboardingOpen(true)}
            showIdeas={()=>setIdeasSettingsOpen(true)} onRefresh={desk.refresh} onSources={openSources}/>
        ) : section === 'Graph' ? (
          <Graph key={workspace.id + companyId} id={companyId} onActivity={openActivity} notices={notices} onPlan={planQuestion} openCompany={openCompany} onRefresh={desk.refresh}/>
        ) : section === 'Workflows' ? (
          <Builder openDocument={openLibraryDocument} localModel={workspace.id !== 'sample' && inference.state === 'ready' && inference.providerTier === 'local' && (inference.jsonSchemaAvailable || inference.toolCallingAvailable)} onMatch={reviewMatch} openCall={openCall} key={workspace.id} seed={workflowSeed} notices={notices} onActivity={openActivity} onPlan={planQuestion} onRefresh={desk.refresh}/>
        ) : section === 'Reports' ? (
          <Reports key={workspace.id} id={reportId} select={setReportId} notices={notices} onActivity={openActivity}
            modelReady={inference.state === 'ready'} create={() => { storeThread(null); createReport(); }}
            onAsk={text => void handleQuickStart(text, [], false, 'view')} />
        ) : section === 'Watchlist' ? (
          companyId ? <CompanyPage
            openCall={openCall}
            planCall={() => { navigate('Calls'); setDraftCompany(companyId); setDraftCall(true); }}
            openDocument={openLibraryDocument}
            freshness={desk.data?.freshness?.[companyId]} key={companyId} id={companyId} notices={notices} onActivity={openActivity}
            onRefresh={desk.refresh} onPlan={planQuestion} onExplain={setExplainId} openCompany={openCompany}
            onAsk={name => void handleQuickStart('Show available evidence for ' + name + '.', [], false, 'view')} />
          : <Watchlist initialReview={deskReview} key={workspace.id + '/' + (deskReview?.runId ?? '')} notices={notices} onActivity={openActivity} onRefresh={desk.refresh}
            getSweepThread={getSweepThread} openCompany={openCompany} onMatch={reviewMatch} onExplain={(id, citation) => setExplainId(citation ?? id)} />
        ) : section === 'Claims' ? (
          <Claims key={workspace.id + '/' + (claimId ?? '')} initialClaim={claimId} openDocument={openLibraryDocument} notices={notices} onActivity={openActivity} onRefresh={desk.refresh}
            onThread={openReviewThread}
            onPlan={planQuestion} onExplain={setExplainId} />
        ) : section ? (
          <ThreadDirectory threads={threads} select={setSelectedThreadId}/>
        ) : <>
        {!selectedThread && workspaceNotices}
        {selectedThread ? (
          <ThreadWorkspace
            key={workspace.id}
            workspaceNotices={workspaceNotices}
            sample={workspace.id === 'sample'}
            onOpenCall={openCall}
            onOpenDocument={(id, page, record, mark) => {
              openLibraryDocument(id, page, record, mark);
              setFilingSearch({ threadId: selectedThread.id, documents: new Set([id]) });
            }}
            onSearchFilings={() => {
              const documents = new Set<string>();
              for (const turn of threadMessages[selectedThread.id] ?? []) {
                for (const card of turn.grounding?.cards ?? []) {
                  if (card.citation) documents.add(card.citation.documentId);
                }
              }
              navigate('Library');
              setFilingSearch({ threadId: selectedThread.id, documents });
            }}
            onActivity={openActivity} onCreateReport={createReport} notices={notices} modelReady={inference.state === 'ready'}
            thread={selectedThread}
            run={runs[selectedThread.id] ?? null}
            findings={findings[selectedThread.id] ?? []}
            blocks={blocks[selectedThread.id] ?? []}
            messages={threadMessages[selectedThread.id] ?? []}
            catalogueRoute={catalogueRoutes[selectedThread.id] ?? null}
            fetchReports={fetchReports}
            artifacts={threadArtifacts[selectedThread.id] ?? []}
            responding={respondingThreads[selectedThread.id] ?? false}
            progressDetail={activity.turns[selectedThread.id]?.detail ?? null}
            pendingReceipts={activity.turns[selectedThread.id]?.receipts}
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
          <StartScreen onReviewSweep={target => { navigate('Watchlist'); setDeskReview(target); }}
            onReviewThread={openReviewThread} onCall={openCall} onClaim={openTrackedClaim} onDocument={openLibraryDocument}
            onDraftCall={() => { navigate('Calls'); setDraftCall(true); }}
            onCompany={openCompany}
            key={workspace.id}
            onSkill={skill => void handlePrepareSkill(skill)} desk={desk.data} deskError={desk.error} onRefresh={desk.refresh} onNavigate={navigate}
            loading={loading || workspaceSwitching}
            sample={workspace.id === 'sample'}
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

      {explainId && (
        <ExplainDialog
          openDocument={openLibraryDocument}
          id={typeof explainId === 'string' ? explainId : 'record/' + explainId.backendRecordId}
          citation={typeof explainId === 'string' ? undefined : explainId}
          onClose={() => setExplainId(null)}
        />
      )}
      {paletteOpen && (
        <CommandPalette
          onCommand={command => void prepareCommand(command)}
          onNavigate={navigate}
          onSettings={openSettings}
          companies={desk.data?.companies}
          onCompany={openCompany}
          threads={threads}
          onClose={() => setPaletteOpen(false)}
          onCreate={startNewThread}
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
          sample={workspace.id==='sample'}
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
      {activityOpen && <ActivitySheet call={openCall} data={desk.data} close={closeActivity} select={setSelectedThreadId}
        library={()=>navigate('Library')} report={id=>{setReportId(id);navigate('Reports');}}/>}
      {linkError && <Dialog title="Couldn’t open link" onClose={() => setLinkError('')}>
        <p className="link-error" role="alert">{linkError}</p>
      </Dialog>}
      {onboardingOpen && (
        <OnboardingDialog
          cachedStatus={inference}
          onClose={() => setOnboardingOpen(false)}
          onDone={async sample => {
            if (sample) {
              enter(await switchWorkspace('sample'));
              return;
            }
            setInference(await getInferenceStatus());
            setOnboardingOpen(false);
            navigate('Desk');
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

export function reportDocumentRequest(request: StartReportRequest, sample: boolean): DocumentRequestInput {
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



export function afterNextPaint() {
  return new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  });
}

function lastVisit(stamp: number) {
  const age = elapsed(stamp);
  if (age === 'now') return 'Opened just now';
  return /^\d+[mh]$/.test(age) ? 'Last opened ' + age + ' ago' : 'Last opened ' + age;
}
