import { PRODUCT_NAME } from '@/brand';
import { Channel, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type {
  Citation, CitationDetails,
  ReferenceLink, ReferenceLinkInput,
  ReferenceAliasCandidate,
  SavedResearchAnswer,
  CommandDescriptor,
  Readiness,
  Artifact,
  ArtifactKind,
  ArtifactSummary,
  AliasDecision,
  AliasTableExport,
  ActionOutcome,
  ConversationTurn,
  Finding,
  FindingDismissal,
  FindingNote,
  FollowUp,
  FollowUpAction,
  FollowUpAnchor,
  FollowUpEvent,
  EdgeReviewDecision,
  EdgeReviewOutcome,
  EgressSummary,
  ImportedWorkbook,
  ImportedDataset,
  ImportedPdf,
  InferenceStatus,
  ModelEdgeReview,
  NewThreadInput,
  PersistedRun,
  PinnedViewRefresh,
  PromptViewPlan,
  PromotedView,
  ReindexStatus,
  RoutedInput,
  ResearchCompanyPage,
  FetchReport,
  FetchReceipt,
  IntentFrame,
  PublicEgressEntry,
  PublicSnapshot,
  SourceOverview,
  PackStatus,
  PackSyncOutcome,
  PackSyncSummary,
  CatalogueDataset,
  CatalogueBrowseOptions, CataloguePage, DatasetRowsPage, SourceAsset,
  CatalogueCategorySummary,
  CatalogueSearchHit,
  CatalogueSourceSummary,
  CatalogueSyncOutcome,
  CoverageCard,
  DatasetAnswer,
  DatasetFetchOutcome,
  DatasetLink,
  EnforcementMatch,
  HostReachability,
  PromotionCandidate,
  SourceRegisterEntry,
  ConceptSummary,
  PlaybookResult,
  ParsedTerminalCommand,
  SavedReport,
  SkillManifest,
  SkillPlan,
  SkillSelection,
  TerminalBlock,
  ThreadContextView,
  MessageContextDetails,
  SubjectState,
  ThreadMessage,
  ThreadSummary,
  ViewManifest,
  WorkbookEntity,
  PdfTextChunk,
  SourceQuery, SourceSyncResult, DataLayer, CheckSuite, CheckRun, CheckResult,
  DocumentChange, DocumentDepth, DocumentOptions, DocumentScope, DocumentTemplateId,
  Scope, CheckCoverageReport, SourceMatrixRow, SourceFreshness,
  Disagreement, ResolutionDecision, ValueTrace,
  WorkspaceId, WorkspaceState,
} from '@contracts/index';

export const terminalCatalogue = () => invoke<CommandDescriptor[]>('terminal_catalogue');
export const buildResearchAnswer = (threadId: string, blockId: string, refresh = false, interpretation: string | null = null) => invoke<SavedResearchAnswer>('build_research_answer', { threadId, blockId, interpretation, refresh });
export const authorizeResearchExport = (answerId: string, threadId: string, blockId: string) => invoke<void>('authorize_research_export', { answerId, threadId, blockId });

export const isDesktopRuntime = () =>
  typeof window !== 'undefined' && window.__TAURI_INTERNALS__ !== undefined;

export interface IndexProgress {
  state: 'queued' | 'running' | 'complete' | 'failed';
  fileName: string;
  current: number;
  total: number;
  message: string;
}

export type ReasonPart =
  | { kind: 'text'; text: string }
  | { kind: 'entity'; id: string; name: string };

export interface CompanyIdea {
  id: string;
  entity: { id: string; name: string; nameAr: string | null; sector: string | null; symbol: string | null; sample: boolean };
  reason: ReasonPart[];
  badge: 'your_work' | 'your_topics' | 'trending' | 'new_filing' | 'disclosures' | 'flag' | 'new_to_you' | 'sample';
  primary: FollowUp;
  more: FollowUp[];
  why: Array<{ family: string; text: string; source: string; asOf: number; private: boolean }>;
  score: { trend: string; data: string; relation: string; personal: string; topicMatch: string; total: string };
}

export type IdeaTile =
  | { kind: 'idea'; idea: CompanyIdea }
  | { kind: 'add_companies'; action: FollowUp }
  | { kind: 'paste_figures'; action: FollowUp }
  | { kind: 'create_report'; action: FollowUp };

export interface StartModel {
  statusLine: { text: ReasonPart[]; tone: 'calm' | 'attention' };
  notice: { text: string; action: FollowUpAction; dismissKey: string } | null;
  resume: { threadId: string; title: string; openItems: string; updatedAt: number } | null;
  ideas: {
    ideas: IdeaTile[];
    page: number;
    hasMore: boolean;
    mix: 'mixed' | 'trends_only' | 'work_only' | 'sample';
    computedAt: number;
    sourcesAsOf: Array<{ source: string; asOf: number }>;
  };
  moreWays: FollowUp[];
  availability: { entityCount: number; factCount: number; documentCount: number; offline: boolean };
  sample: { active: boolean; available: boolean };
  composerPlaceholder: string;
}

export interface TrendArticle {
  url: string;
  title: string;
  domain: string | null;
  sourceCountry: string | null;
  publishedAt: number | null;
  source: string;
  snapshotSha256: string;
}

export interface IdeaSettings {
  enabled: boolean;
  useHistory: boolean;
  useTrends: boolean;
  refreshOnLaunch: boolean;
  hiddenCompanies: Array<{ entityId: string; name: string; dismissedAt: number }>;
}

export interface PastedTable {
  id: string;
  documentId: string;
  rows: number;
  columns: number;
  shape: 'metric_by_period' | 'needs_mapping';
  mapping: { headerRow: number; metricColumn: number } | null;
  locators: string[];
}

export interface DocumentSectionInfo {
  number: string;
  id: string;
  title: string;
  state: 'filled' | 'partial' | 'stub';
  origin: 'deterministic' | 'enriched';
  enrichable: boolean;
}

export interface DocumentVersionInfo {
  artifactId: string;
  parentArtifactId: string | null;
  version: number;
  template: string;
  kind: ArtifactKind;
  fingerprint: string;
  valuesChanged: number;
  createdAt: string;
}

export interface DocumentArtifactInfo {
  artifactId: string;
  jobId: string | null;
  template: DocumentTemplateId;
  options: DocumentOptions;
  version: number;
  fingerprint: string;
  citationCount: number;
  claimsDropped: number;
  openQuestions: number;
  pageCount: number | null;
  compositionNotes: string[];
  sections: DocumentSectionInfo[];
  versions: DocumentVersionInfo[];
}

export interface PlannedDocumentNode {
  id: string;
  number: string;
  title: string;
  state: 'ready' | 'partial' | 'stub';
  producers: string[];
  slotCount: number;
  wouldContain: string;
  unlock: FollowUpAction | null;
  children: PlannedDocumentNode[];
}

export interface DocumentPlanInfo {
  template: DocumentTemplateId;
  depth: DocumentDepth;
  nodes: PlannedDocumentNode[];
  estimatedPagesMin: number;
  estimatedPagesMax: number;
  ready: number;
  partial: number;
  stub: number;
  fingerprint: string;
}

export interface DocumentRequestInput {
  template: DocumentTemplateId;
  scope: DocumentScope;
  depth: DocumentDepth;
  formats: ArtifactKind[];
  options: DocumentOptions;
  improveWording: boolean;
  targetNodeId?: string | null;
}

export interface DocumentJobInfo {
  id: string;
  threadId: string;
  template: DocumentTemplateId;
  depth: DocumentDepth;
  scope: DocumentScope;
  formats: ArtifactKind[];
  improveWording: boolean;
  targetNodeId: string | null;
  plan: DocumentPlanInfo | null;
  state: 'planned' | 'running' | 'delivered' | 'enriching' | 'completed' | 'failed' | 'cancelled';
  phase: string | null;
  artifactV1: string | null;
  artifactV2: string | null;
}

export interface DocumentJobResult {
  job: DocumentJobInfo;
  artifacts: Artifact[];
}

export interface DocumentProgress {
  jobId: string;
  phase: string;
  done: number;
  total: number;
  nodeId: string | null;
  etaSeconds: number | null;
}

export interface DocumentProgressError {
  jobId: string;
  error: string;
}

export interface DocumentParagraphDiff {
  fromArtifactId: string;
  toArtifactId: string;
  valuesChanged: number;
  changes: Array<{ slotId: string; section: string; before: string; after: string }>;
}

export async function getReadiness() {
  requireDesktopRuntime();
  return invoke<Readiness>('readiness');
}

export async function syncPublicSource(sourceId: string, query: SourceQuery, requestId?: string) {
  requireDesktopRuntime();
  return changed(invoke<SourceSyncResult>('sync_public_source', { sourceId, query, requestId }));
}
export async function checkCoverage(scope: string, layer: DataLayer) {
  requireDesktopRuntime(); return invoke<CheckCoverageReport>('check_coverage', { scope, layer });
}
export async function sourceMatrix(entity: string | null, layer: DataLayer) {
  requireDesktopRuntime(); return invoke<SourceMatrixRow[]>('source_matrix', { entity, layer });
}
export async function freshnessMap(layer: DataLayer) {
  requireDesktopRuntime(); return invoke<SourceFreshness[]>('freshness_map', { layer });
}
export async function runCheckSuite(suite: CheckSuite, layer: DataLayer) {
  requireDesktopRuntime(); return changed(invoke<CheckRun>('run_check_suite', { suite, layer }));
}
export async function listCheckResults(checkRunId: string, layer: DataLayer) {
  requireDesktopRuntime(); return invoke<CheckResult[]>('list_check_results', { checkRunId, layer });
}
export async function listSuites(scope: Scope, layer: DataLayer) {
  requireDesktopRuntime(); return invoke<CheckSuite[]>('list_suites', { scope, layer });
}
export async function saveSuite(suite: CheckSuite, layer: DataLayer) {
  requireDesktopRuntime(); return changed(invoke<CheckSuite>('save_suite', { suite, layer }));
}
export async function listDisagreements(entity: string | null, layer: DataLayer) {
  requireDesktopRuntime(); return invoke<Disagreement[]>('list_disagreements', { entity, layer });
}
export async function resolveDisagreement(decision: ResolutionDecision, layer: DataLayer) {
  requireDesktopRuntime(); return changed(invoke<Disagreement>('resolve_disagreement', { decision, layer }));
}
export const listReferenceLinks = () => invoke<ReferenceLink[]>('list_reference_links');
export const listReferenceAliasCandidates = () => invoke<ReferenceAliasCandidate[]>('list_reference_alias_candidates');
export const reviewReferenceAlias = (candidateId: string, approve: boolean, reason: string) => invoke<void>('review_reference_alias', { candidateId, approve, reason });
export const adoptReferenceAlias = (candidateId: string, reason: string) => invoke<string>('adopt_reference_alias', { candidateId, reason });
export const linkReferenceEntity = (input: ReferenceLinkInput) => changed(invoke<ReferenceLink>('link_reference_entity', { input }));
export const refreshReferenceLinks = () => changed(invoke<number>('refresh_reference_links'));

export async function traceValue(claimId: string, layer: DataLayer, checkRunId: string | null = null) {
  requireDesktopRuntime(); return invoke<ValueTrace>('trace_value', { claimId, checkRunId, layer });
}

export const citationDetails = (citation: Citation, layer: DataLayer) => invoke<CitationDetails>('citation_details', { citation, layer });
export const saveOriginalEvidence = (documentId: string) => invoke<string | null>('save_original_evidence', { documentId });

async function changed<T>(operation: Promise<T>): Promise<T> {
  try { return await operation; }
  finally { window.dispatchEvent(new Event('workbench-data-changed')); }
}

export interface InferenceConfiguration {
  managed: boolean;
  mode: 'unconfigured' | 'local' | 'managed';
  baseUrl: string | null;
  model: string | null;
  providerLabel: string | null;
}

export interface LocalInferenceInput {
  baseUrl: string;
  model: string;
  providerLabel: string;
}

export async function getHealth() {
  requireDesktopRuntime();
  return invoke<string>('health');
}

export async function getReindexStatus() {
  requireDesktopRuntime();
  return invoke<ReindexStatus>('reindex_status');
}

export async function getInferenceStatus() {
  requireDesktopRuntime();
  return invoke<InferenceStatus>('inference_status');
}

export async function getInferenceConfiguration() {
  requireDesktopRuntime();
  return invoke<InferenceConfiguration>('inference_configuration');
}

export async function configureLocalInference(input: LocalInferenceInput) {
  requireDesktopRuntime();
  return invoke<InferenceStatus>('configure_local_inference', { input });
}

export async function refreshInferenceStatus() {
  requireDesktopRuntime();
  return changed(invoke<InferenceStatus>('refresh_inference_status'));
}

export async function quickInferenceStatus(manual = false) {
  requireDesktopRuntime();
  return invoke<InferenceStatus>('quick_inference_status', { manual });
}

export async function saveEgressLog() {
  requireDesktopRuntime();
  return invoke<string | null>('save_egress_log');
}

export async function getEgressSummary(runId: string | null) {
  requireDesktopRuntime();
  return invoke<EgressSummary>('egress_summary', { runId });
}

export async function listThreads() {
  requireDesktopRuntime();
  return invoke<ThreadSummary[]>('list_threads');
}

export async function createThread(input: NewThreadInput) {
  requireDesktopRuntime();
  return changed(invoke<ThreadSummary>('create_thread', { input }));
}

export async function getWorkspaceState() {
  requireDesktopRuntime();
  return invoke<WorkspaceState>('workspace_state');
}

export async function switchWorkspace(workspace: WorkspaceId) {
  requireDesktopRuntime();
  return changed(invoke<WorkspaceState>('switch_workspace', { workspace }));
}

export async function resetSampleWorkspace() {
  requireDesktopRuntime();
  return changed(invoke<WorkspaceState>('reset_sample_workspace'));
}

export async function getStartModel(
  page = 0,
  entityId: string | null = null,
  visitStartedAt: number | null = null,
) {
  requireDesktopRuntime();
  return invoke<StartModel>('start_model', { page, entityId, visitStartedAt });
}

export async function startIdeaTrendRefresh(force = false) {
  requireDesktopRuntime();
  return invoke<boolean>('start_idea_trend_refresh', { force });
}

export async function listTrendArticles(entityId: string) {
  requireDesktopRuntime();
  return invoke<TrendArticle[]>('list_trend_articles', { entityId });
}

export async function getIdeaSettings() {
  requireDesktopRuntime();
  return invoke<IdeaSettings>('idea_settings');
}

export async function setIdeaPreference(
  key: 'enabled' | 'use_history' | 'use_trends' | 'refresh_on_launch',
  enabled: boolean,
) {
  requireDesktopRuntime();
  return changed(invoke<void>('set_idea_preference', { key, enabled }));
}

export async function resetIdeaHistoryInfluence() {
  requireDesktopRuntime();
  return changed(invoke<void>('reset_idea_history_influence'));
}

export async function restoreHiddenIdeaCompany(entityId: string) {
  requireDesktopRuntime();
  return changed(invoke<void>('restore_hidden_idea_company', { entityId }));
}

export async function dismissStartNotice(dismissKey: string) {
  requireDesktopRuntime();
  return invoke<void>('dismiss_start_notice', { dismissKey });
}

export async function recordIdeaEvent(
  ideaId: string,
  entityId: string | null,
  event: 'shown' | 'opened' | 'dismissed' | 'why_opened' | 'followed',
) {
  requireDesktopRuntime();
  return invoke<void>('record_idea_event', { ideaId, entityId, event });
}

export async function setIdeasEnabled(enabled: boolean) {
  requireDesktopRuntime();
  return changed(invoke<void>('set_ideas_enabled', { enabled }));
}

export async function routeInput(threadId: string, text: string) {
  requireDesktopRuntime();
  return invoke<RoutedInput>('route_input', { threadId, text });
}

export async function listResearchCompanies(search = '', offset = 0, limit = 20) {
  requireDesktopRuntime();
  return invoke<ResearchCompanyPage>('list_research_companies', { search, offset, limit });
}

export async function fetchOpenData(messageId: string, frame: IntentFrame, noExternalFetch = false) {
  requireDesktopRuntime();
  return invoke<FetchReport>('fetch_open_data', { messageId, frame, noExternalFetch });
}

export async function getFetchReport(messageId: string) {
  requireDesktopRuntime();
  return invoke<FetchReport | null>('get_fetch_report', { messageId });
}

export async function getPublicSnapshot(documentId: string) {
  requireDesktopRuntime();
  return invoke<PublicSnapshot | null>('get_public_snapshot', { documentId });
}

export async function listPublicSources() {
  requireDesktopRuntime();
  return invoke<SourceOverview[]>('list_public_sources');
}

export async function getPackStatus() {
  requireDesktopRuntime();
  return invoke<PackStatus[]>('pack_status');
}

export async function refreshPacks(sourceId: string | null = null, requestId?: string) {
  requireDesktopRuntime();
  return changed(invoke<PackSyncSummary>('refresh_packs', { sourceId, requestId }));
}

export async function importPackFile(sourceId: string, path: string, datasetId: string | null = null) {
  requireDesktopRuntime();
  return changed(invoke<PackSyncOutcome>('import_pack_file', { sourceId, datasetId, path }));
}

export async function getSourceRegister() {
  requireDesktopRuntime();
  return invoke<SourceRegisterEntry[]>('source_register');
}

export async function getHostReachability() {
  requireDesktopRuntime();
  return invoke<HostReachability[]>('host_reachability');
}

export async function getCatalogueSources() {
  requireDesktopRuntime();
  return invoke<CatalogueSourceSummary[]>('catalogue_sources');
}

export async function listCatalogueDatasets(sourceId: string | null = null, includeRemoved = false, limit = 200) {
  requireDesktopRuntime();
  return invoke<CatalogueDataset[]>('catalogue_datasets', { sourceId, includeRemoved, limit });
}

export async function getCatalogueCategories(sourceId: string | null = null) {
  requireDesktopRuntime();
  return invoke<CatalogueCategorySummary[]>('catalogue_categories', { sourceId });
}

export interface CatalogueBrowseFilters {
  sourceId?: string | null;
  category?: string | null;
  publisher?: string | null;
  frequency?: string | null;
  level?: string | null;
  licence?: string | null;
  limit?: number;
  query?: string | null;
  localOnly?: boolean;
  offset?: number;
}

export async function browseCatalogue(filters: CatalogueBrowseFilters = {}) {
  requireDesktopRuntime();
  return invoke<CatalogueDataset[]>('browse_catalogue', {
    sourceId: filters.sourceId ?? null,
    category: filters.category ?? null,
    publisher: filters.publisher ?? null,
    frequency: filters.frequency ?? null,
    level: filters.level ?? null,
    licence: filters.licence ?? null,
    limit: filters.limit ?? 300,
    query: filters.query ?? null,
    localOnly: filters.localOnly ?? false,
    offset: filters.offset ?? 0,
  });
}

export async function getCataloguePage(options: CatalogueBrowseOptions) {
  requireDesktopRuntime();
  return invoke<CataloguePage>('catalogue_page', { options });
}

export async function getDatasetRows(datasetId: string, tableId: string, offset = 0, limit = 50) {
  requireDesktopRuntime();
  return invoke<DatasetRowsPage>('dataset_rows', { datasetId, tableId, offset, limit });
}

export async function browseSourceAssets(kind: 'documents' | 'registers', query = '') {
  requireDesktopRuntime();
  return invoke<SourceAsset[]>('browse_source_assets', { kind, query });
}

export async function listenPackUpdates(listener: () => void): Promise<UnlistenFn> {
  return listen('pack-updated', listener);
}

export async function searchCatalogue(query: string, limit = 20, options?: CatalogueBrowseOptions) {
  requireDesktopRuntime();
  return invoke<CatalogueSearchHit[]>('catalogue_search', { query, limit, options: options ?? null });
}

export async function getCoverageFor(topic: string, arabic = false) {
  requireDesktopRuntime();
  return invoke<CoverageCard>('coverage_for', { topic, arabic });
}

export async function syncCatalogues(sourceId: string | null = null, requestId?: string) {
  requireDesktopRuntime();
  return changed(invoke<CatalogueSyncOutcome[]>('sync_catalogues', { sourceId, requestId }));
}

export async function importCatalogueFile(sourceId: string, path: string) {
  requireDesktopRuntime();
  return changed(invoke<CatalogueSyncOutcome>('import_catalogue_file', { sourceId, path }));
}

export async function fetchDataset(datasetId: string, resourceId: string | null = null) {
  requireDesktopRuntime();
  return changed(invoke<DatasetFetchOutcome>('fetch_dataset', { datasetId, resourceId }));
}

export async function importDatasetFile(datasetId: string, path: string, resourceId: string | null = null) {
  requireDesktopRuntime();
  return changed(invoke<DatasetFetchOutcome>('import_dataset_file', { datasetId, resourceId, path }));
}

export async function getDatasetAnswer(datasetId: string) {
  requireDesktopRuntime();
  return invoke<DatasetAnswer>('dataset_answer', { datasetId });
}

export async function pinDataset(datasetId: string) {
  requireDesktopRuntime();
  return changed(invoke<void>('pin_dataset', { datasetId }));
}

export async function exportDatasetAppendix(datasetId: string, path: string) {
  requireDesktopRuntime();
  return changed(invoke<void>('export_dataset_appendix', { datasetId, path }));
}

export async function rebuildDatasetLineage() {
  requireDesktopRuntime();
  return changed(invoke<number>('rebuild_dataset_lineage'));
}

export async function listDatasetLinks() {
  requireDesktopRuntime();
  return invoke<DatasetLink[]>('dataset_links');
}

export async function getPromotionQueue() {
  requireDesktopRuntime();
  return invoke<PromotionCandidate[]>('promotion_queue');
}

export async function exportPromotionQueue() {
  requireDesktopRuntime();
  return invoke<string>('export_promotion_queue');
}

export async function getEnforcementHistory(names: string[]) {
  requireDesktopRuntime();
  return invoke<EnforcementMatch[]>('enforcement_history', { names });
}

export async function suggestDatasetMapping(datasetId: string, note: string | null = null) {
  requireDesktopRuntime();
  return changed(invoke<void>('suggest_dataset_mapping', { datasetId, note }));
}

export async function getConceptCatalogue() {
  requireDesktopRuntime();
  return invoke<ConceptSummary[]>('concept_catalogue');
}

export async function runPlaybook(playbookId: string, conceptId: string | null = null, window: number | null = null, arabic = false) {
  requireDesktopRuntime();
  return invoke<PlaybookResult>('run_playbook', { playbookId, conceptId, window, arabic });
}

export async function importLibraryPdf(fileName: string, bytes: number[], pageCount: number, chunks: PdfTextChunk[], docType: string | null = null, issuer: string | null = null, language: string | null = null) {
  requireDesktopRuntime();
  return changed(invoke<string>('import_library_pdf', { fileName, bytes, pageCount, chunks, docType, issuer, language }));
}

export async function importRegisterHtml(registryId: string, path: string) {
  requireDesktopRuntime();
  return changed(invoke<number>('import_register_html', { registryId, path }));
}

export async function listPublicEgress() {
  requireDesktopRuntime();
  return invoke<PublicEgressEntry[]>('list_public_egress');
}

export async function setPublicSourceEnabled(sourceId: string, enabled: boolean) {
  requireDesktopRuntime();
  return invoke<void>('set_public_source_enabled', { sourceId, enabled });
}

export async function getPublicOffline() {
  requireDesktopRuntime();
  return invoke<boolean>('public_offline');
}

export async function setPublicOffline(offline: boolean) {
  requireDesktopRuntime();
  return invoke<void>('set_public_offline', { offline });
}

export interface FetchProgress {
  messageId: string;
  ordinal: number;
  receipt: FetchReceipt;
}

export async function onConversationFetch(listener: (progress: FetchProgress) => void): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<FetchProgress>('conversation-fetch', (event) => listener(event.payload));
}

export async function setThreadPinned(threadId: string, pinned: boolean) {
  requireDesktopRuntime();
  return invoke<ThreadSummary>('set_thread_pinned', { threadId, pinned });
}

export async function getThreadContext(threadId: string) {
  requireDesktopRuntime();
  return invoke<ThreadContextView>('get_thread_context', { threadId });
}

export async function setThreadContextPins(threadId: string, pins: SubjectState) {
  requireDesktopRuntime();
  return changed(invoke<ThreadContextView>('set_thread_context_pins', { threadId, pins }));
}

export async function getMessageContext(messageId: string) {
  requireDesktopRuntime();
  return invoke<MessageContextDetails>('get_message_context', { messageId });
}

export async function listThreadMessages(threadId: string) {
  requireDesktopRuntime();
  return invoke<ThreadMessage[]>('list_thread_messages', { threadId });
}

export async function planFollowUps(threadId: string, anchor: FollowUpAnchor) {
  requireDesktopRuntime();
  return invoke<FollowUp[]>('plan_follow_ups', { threadId, anchor });
}

export async function runFollowUp(threadId: string, followUpId: string) {
  requireDesktopRuntime();
  return changed(invoke<ActionOutcome>('run_follow_up', { threadId, followUpId }));
}

export async function recordFollowUpEvent(
  followUpId: string,
  event: FollowUpEvent,
  threadId: string | null = null,
) {
  requireDesktopRuntime();
  return invoke<void>('record_follow_up_event', { threadId, followUpId, event });
}

export async function listSkills() {
  requireDesktopRuntime();
  return invoke<SkillManifest[]>('list_skills');
}

export async function selectSkill(threadId: string, request: string) {
  requireDesktopRuntime();
  return invoke<SkillSelection>('select_skill', { threadId, request });
}

export async function planSkill(threadId: string, skillId: string, request: string) {
  requireDesktopRuntime();
  return invoke<SkillPlan>('plan_skill', { threadId, skillId, request });
}

export async function executeSkill(
  threadId: string,
  plan: SkillPlan,
  messageId: string | null = null,
) {
  requireDesktopRuntime();
  return invoke<Artifact[]>('execute_skill', { threadId, plan, messageId });
}

export async function listArtifacts(threadId: string) {
  requireDesktopRuntime();
  return invoke<ArtifactSummary[]>('list_artifacts', { threadId });
}

export async function getArtifact(artifactId: string) {
  requireDesktopRuntime();
  return invoke<Artifact>('get_artifact', { artifactId });
}

export async function getDocumentInfo(artifactId: string) {
  requireDesktopRuntime();
  return invoke<DocumentArtifactInfo | null>('get_document_info', { artifactId });
}

export async function reviseDocument(artifactId: string, change: DocumentChange) {
  requireDesktopRuntime();
  return invoke<Artifact>('revise_document', { artifactId, change });
}

export async function refreshDocument(artifactId: string) {
  requireDesktopRuntime();
  return invoke<Artifact>('refresh_document', { artifactId });
}

export async function planDocument(artifactId: string, template: DocumentTemplateId, depth: DocumentDepth) {
  requireDesktopRuntime();
  return invoke<DocumentPlanInfo>('plan_document', { artifactId, template, depth });
}

export async function planThreadDocument(threadId: string, template: DocumentTemplateId, depth: DocumentDepth, options?: DocumentOptions) {
  requireDesktopRuntime();
  return invoke<DocumentPlanInfo>('plan_thread_document', { threadId, template, depth, options });
}

export async function planWorkspaceDocument(template: DocumentTemplateId, depth: DocumentDepth, options: DocumentOptions) {
  requireDesktopRuntime();
  return invoke<DocumentPlanInfo>('plan_workspace_document', { template, depth, options });
}

export async function createDocumentReport(artifactId: string, request: DocumentRequestInput) {
  requireDesktopRuntime();
  return invoke<DocumentJobResult>('create_document_report', { artifactId, request });
}

export async function createThreadDocumentReport(threadId: string, request: DocumentRequestInput) {
  requireDesktopRuntime();
  return changed(invoke<DocumentJobResult>('create_thread_document_report', { threadId, request }));
}

export async function getDocumentJob(jobId: string) {
  requireDesktopRuntime();
  return invoke<DocumentJobInfo>('get_document_job', { jobId });
}

export async function getDocumentParagraphDiff(fromArtifactId: string, toArtifactId: string) {
  requireDesktopRuntime();
  return invoke<DocumentParagraphDiff>('document_paragraph_diff', { fromArtifactId, toArtifactId });
}

export async function getResumableDocumentJobs() {
  requireDesktopRuntime();
  return invoke<DocumentJobInfo[]>('resumable_document_jobs');
}

export async function cancelDocumentJob(jobId: string) {
  requireDesktopRuntime();
  return invoke<DocumentJobInfo>('cancel_document_job', { jobId });
}

export async function onDocumentProgress(listener: (progress: DocumentProgress) => void): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<DocumentProgress>('document-progress', (event) => listener(event.payload));
}

export async function onDocumentProgressError(listener: (failure: DocumentProgressError) => void): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<DocumentProgressError>('document-progress-error', (event) => listener(event.payload));
}

export async function getArtifactPreview(artifactId: string, page = 0) {
  requireDesktopRuntime();
  return invoke<number[]>('artifact_preview', { artifactId, page });
}

export async function readArtifactBytes(artifactId: string) {
  requireDesktopRuntime();
  return invoke<number[]>('read_artifact_bytes', { artifactId });
}

export async function saveChartArtifact(messageId: string, chartId: string) {
  requireDesktopRuntime();
  return invoke<Artifact[]>('save_chart_artifact', { messageId, chartId });
}

export async function openArtifact(artifactId: string) {
  requireDesktopRuntime();
  return invoke<void>('open_artifact', { artifactId });
}

export async function saveArtifactAs(artifactId: string) {
  requireDesktopRuntime();
  return invoke<string | null>('save_artifact_as', { artifactId });
}

export async function regenerateArtifact(artifactId: string) {
  requireDesktopRuntime();
  return invoke<Artifact>('regenerate_artifact', { artifactId });
}

export async function deleteArtifact(artifactId: string) {
  requireDesktopRuntime();
  return invoke<void>('delete_artifact', { artifactId });
}

export async function sendThreadMessage(
  threadId: string,
  messageId: string,
  content: string,
  deepResearch = false,
) {
  requireDesktopRuntime();
  return invoke<ConversationTurn>('send_thread_message', {
    threadId,
    messageId,
    content,
    deepResearch,
  });
}

export async function cancelThreadMessage(threadId: string) {
  requireDesktopRuntime();
  return invoke<boolean>('cancel_thread_message', { threadId });
}

export async function retryThreadMessage(threadId: string, messageId: string) {
  requireDesktopRuntime();
  return invoke<ConversationTurn>('retry_thread_message', { threadId, messageId });
}

export async function deleteThread(threadId: string) {
  requireDesktopRuntime();
  return invoke<void>('delete_thread', { threadId });
}

export async function parseTerminalCommand(input: string) {
  requireDesktopRuntime();
  return invoke<ParsedTerminalCommand>('parse_terminal_command', { input });
}

export async function executeTerminalCommand(threadId: string, input: string, command: string) {
  requireDesktopRuntime();
  return changed(invoke<TerminalBlock>('execute_terminal_command', { threadId, input, command }));
}

export async function listTerminalBlocks(threadId: string) {
  requireDesktopRuntime();
  return invoke<TerminalBlock[]>('list_terminal_blocks', { threadId });
}

export async function pinTerminalBlock(threadId: string, blockId: string) {
  requireDesktopRuntime();
  return invoke<ViewManifest>('pin_terminal_block', { threadId, blockId });
}

export async function refreshPinnedThread(threadId: string) {
  requireDesktopRuntime();
  return invoke<PinnedViewRefresh | null>('refresh_pinned_thread', { threadId });
}

export async function promoteTerminalBlock(threadId: string, blockId: string) {
  requireDesktopRuntime();
  return invoke<PromotedView>('promote_terminal_block', { threadId, blockId });
}

export async function listPromotedViews(threadId: string) {
  requireDesktopRuntime();
  return invoke<PromotedView[]>('list_promoted_views', { threadId });
}

export async function planPromptView(threadId: string, prompt: string) {
  requireDesktopRuntime();
  return invoke<PromptViewPlan>('plan_prompt_view', { threadId, prompt });
}

export async function listModelEdgeReviews() {
  requireDesktopRuntime();
  return invoke<ModelEdgeReview[]>('list_model_edge_reviews');
}

export async function reviewModelEdge(reviewKey: string, outcome: EdgeReviewOutcome) {
  requireDesktopRuntime();
  return invoke<EdgeReviewDecision>('review_model_edge', { reviewKey, outcome });
}

export async function mergeEntityAlias(alias: string, entityId: string) {
  requireDesktopRuntime();
  return invoke<AliasDecision>('merge_entity_alias', { alias, entityId });
}

export async function exportAliasTable() {
  requireDesktopRuntime();
  return invoke<AliasTableExport>('export_alias_table');
}

export async function importAliasTable(exported: AliasTableExport) {
  requireDesktopRuntime();
  return invoke<number>('import_alias_table', { export: exported });
}

export async function saveAliasTableFile() {
  requireDesktopRuntime();
  return invoke<string | null>('save_alias_table_file');
}

export async function importAliasTableFile() {
  requireDesktopRuntime();
  return invoke<number | null>('import_alias_table_file');
}

export async function getLatestRun(threadId: string) {
  requireDesktopRuntime();
  return invoke<PersistedRun | null>('latest_run', { threadId });
}

export async function runPreflight(threadId: string) {
  requireDesktopRuntime();
  return changed(invoke<PersistedRun>('run_preflight', { threadId }));
}

export async function runDetection(runId: string) {
  requireDesktopRuntime();
  return changed(invoke<PersistedRun>('run_detection', { runId }));
}

export async function replayPinnedRun(runId: string) {
  requireDesktopRuntime();
  return changed(invoke<PersistedRun>('replay_pinned_run', { runId }));
}

export async function listFindings(runId: string) {
  requireDesktopRuntime();
  return invoke<Finding[]>('list_findings', { runId });
}

export async function dismissFinding(
  runId: string,
  findingFingerprint: string,
  reason: string,
) {
  requireDesktopRuntime();
  return invoke<FindingDismissal>('dismiss_finding', {
    runId,
    findingFingerprint,
    reason,
  });
}

export async function addFindingNote(
  findingFingerprint: string,
  period: string | null,
  note: string,
) {
  requireDesktopRuntime();
  return invoke<FindingNote>('add_finding_note', {
    findingFingerprint,
    period,
    note,
  });
}

export async function listFindingNotes(findingFingerprint: string) {
  requireDesktopRuntime();
  return invoke<FindingNote[]>('list_finding_notes', { findingFingerprint });
}

export async function importPortfolioWorkbook(
  fileName: string,
  bytes: number[],
  sheet?: string,
) {
  requireDesktopRuntime();
  return changed(invoke<ImportedWorkbook>('import_portfolio_workbook', {
    fileName,
    bytes,
    sheet: sheet ?? null,
  }));
}

export async function importManualPortfolioEntities(names: string[]) {
  requireDesktopRuntime();
  return changed(invoke<WorkbookEntity[]>('import_manual_portfolio_entities', { names }));
}

export async function importPastedTable(
  threadId: string,
  raw: string,
  cells: string[][],
  entityId: string | null = null,
) {
  requireDesktopRuntime();
  return changed(invoke<PastedTable>('import_pasted_table', { threadId, raw, cells, entityId }));
}

export async function importAnalystCsv(threadId: string, fileName: string, bytes: number[]) {
  requireDesktopRuntime();
  return changed(invoke<ImportedDataset>('import_analyst_csv', { threadId, fileName, bytes }));
}

export async function importLocalPdf(
  fileName: string,
  companyId: string,
  bytes: number[],
  pageCount: number,
  chunks: PdfTextChunk[],
) {
  requireDesktopRuntime();
  return changed(invoke<ImportedPdf>('import_local_pdf', {
    fileName,
    companyId,
    bytes,
    pageCount,
    chunks,
  }));
}

export async function importThreadPdf(
  threadId: string,
  fileName: string,
  bytes: number[],
  pageCount: number,
  chunks: PdfTextChunk[],
) {
  requireDesktopRuntime();
  return invoke<string>('import_thread_pdf', {
    threadId,
    fileName,
    bytes,
    pageCount,
    chunks,
  });
}

export async function readEvidencePdf(documentId: string) {
  requireDesktopRuntime();
  return invoke<number[]>('read_evidence_pdf', { documentId });
}

export async function exportFindingsWorkbook(runId: string) {
  requireDesktopRuntime();
  return invoke<number[]>('export_findings_workbook', { runId });
}

export async function saveReportExport(runId: string, title: string) {
  requireDesktopRuntime();
  return invoke<SavedReport | null>('save_report_export', { runId, title });
}

export async function onReindexStatusChanged(
  listener: (status: ReindexStatus) => void,
): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<ReindexStatus>('reindex-status-changed', (event) =>
    listener(event.payload),
  );
}

export async function onInferenceStatusChanged(
  listener: (status: InferenceStatus) => void,
): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<InferenceStatus>('inference-status-changed', (event) =>
    listener(event.payload),
  );
}

export async function onStartModelUpdated(listener: () => void): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen('start-model-updated', () => listener());
}

export interface ConversationProgress {
  threadId: string;
  messageId: string;
  stage: 'syncing_data' | 'gathering_evidence' | 'reading_sources' | 'generating' | 'streaming' | 'retrying' | 'completed' | 'cancelled';
  detail: string;
}

export interface ConversationToken {
  threadId: string;
  messageId: string;
  delta: string;
}

export async function onConversationProgress(
  listener: (progress: ConversationProgress) => void,
): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<ConversationProgress>('conversation-progress', (event) =>
    listener(event.payload),
  );
}

export async function onConversationToken(
  listener: (token: ConversationToken) => void,
): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<ConversationToken>('conversation-token', (event) =>
    listener(event.payload),
  );
}

export async function onIndexProgress(
  listener: (progress: IndexProgress) => void,
): Promise<UnlistenFn> {
  requireDesktopRuntime();
  return listen<IndexProgress>('index:progress', (event) => { listener(event.payload); window.dispatchEvent(new Event('workbench-data-changed')); });
}

function requireDesktopRuntime() {
  if (!isDesktopRuntime()) {
    throw new Error(`This action requires the native ${PRODUCT_NAME} runtime.`);
  }
}

export type SourceSelection = { kind: 'dataset'; dataset: CatalogueDataset } | { kind: 'document'; documentId: string; title: string };
export async function getSourceItemsPage(options: import('@contracts/index').SourceBrowseOptions) {
  requireDesktopRuntime();
  return invoke<import('@contracts/index').SourceItemsPage>('source_items_page', { options });
}
export type GovernmentPublisher = import('@contracts/index').GovernmentPublisher;
export type GovernmentCoverage = import('@contracts/index').GovernmentCoverage;
export type DiscoveryAttempt = import('@contracts/index').DiscoveryAttempt;
export type DiscoveryJobStatus = import('@contracts/index').DiscoveryJobStatus;
export interface Publication {
  id: string; publisherId: string; publisher: string; title: string; language: string; kind: string;
  url: string; format: string; topics: string[]; period: string | null; versionDate: string | null;
  publisherUrl?: string | null;
  documentId: string | null; error: string | null; local: boolean;
}
export interface PublicationPage { items: Publication[]; total: number; offset: number; publishers: { id: string; label: string }[]; topics: string[] }
export interface PublicationPreview { documentId: string; passages: { page: number; text: string; anchor: string | null; snapshotSha256: string }[]; total: number; offset: number }
export function getGovernmentCoverage() { requireDesktopRuntime(); return invoke<GovernmentCoverage>('government_coverage'); }
export function getGovernmentDiscoveryJobs(publisherId: string, offset = 0, limit = 10) { requireDesktopRuntime(); return invoke<DiscoveryJobStatus>('government_discovery_jobs', { publisherId, offset, limit }); }
export function controlGovernmentDiscovery(publisherId: string | null, action: 'pause' | 'resume' | 'refresh') { requireDesktopRuntime(); return changed(invoke<void>('government_discovery_control', { publisherId, action })); }
export function getPublicationsPage(query: string, publisher: string | null, topic: string | null, localOnly: boolean, offset = 0, limit = 50) { requireDesktopRuntime(); return invoke<PublicationPage>('publications_page', { query, publisher, topic, localOnly, offset, limit }); }
export function getPublicationPreview(documentId: string, offset = 0, limit = 5) { requireDesktopRuntime(); return invoke<PublicationPreview>('publication_preview', { documentId, offset, limit }); }
export function getPublicationDocument(documentId: string) { requireDesktopRuntime(); return invoke<Publication>('publication_document', { documentId }); }
export function importPublicationFile(publicationId: string, path: string) { requireDesktopRuntime(); return changed(invoke<string>('import_publication_file', { publicationId, path })); }
export function fetchPublication(publicationId: string, forceRefresh = false) { requireDesktopRuntime(); return changed(invoke<string>('fetch_publication', { publicationId, forceRefresh })); }
export function exportPublication(documentId: string, path: string) { requireDesktopRuntime(); return invoke<void>('export_publication', { documentId, path }); }
export interface SourceAssetPage { items: import('@contracts/index').SourceAsset[]; total: number; offset: number; publishers: { id: string; label: string }[]; topics: string[] }
export function getSourceAssetsPage(kind: 'documents' | 'registers', query = '', publisher: string | null = null, topic: string | null = null, offset = 0, limit = 50) { requireDesktopRuntime(); return invoke<SourceAssetPage>('source_assets_page', { kind, query, publisher, topic, offset, limit }); }

export type ModelDownloadProgress = { file: string; received: number; total: number };
export function downloadModelPack(kind: 'ocr' | 'voice' | 'agent_voice' | 'call_controls', onProgress: (value: ModelDownloadProgress) => void) {
  requireDesktopRuntime();
  const progress = new Channel<ModelDownloadProgress>();
  progress.onmessage = onProgress;
  return invoke<boolean>(kind + '_download', { progress });
}

/** Desktop-only commands whose return types belong to a single feature. */
export function desktop<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T> {
  requireDesktopRuntime();
  return invoke<T>(command, args);
}
