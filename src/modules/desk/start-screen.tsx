import { reviewWorkflow } from '@/modules/workflows/model';
import { ArrowUp, ChevronDown, Ellipsis, Table2 } from 'lucide-react';
import { VerifyClaim } from './verify-claim';
import type { SkillManifest, ThreadSummary } from '@contracts/index';
import type { Page } from '@/app/sidebar';
import { Button, Toggle } from '@/ui';
import type { DeskData, DeskReview } from './data';
import {
  Changes,
  DeskPlaceholder,
  TonightCard,
  WatchlistCard,
} from './desk-panels';
import { Starters } from './starters';
import { PRODUCT_NAME } from '@/brand';
import {
  ArrowRight,
  Database,
  FileSpreadsheet,
  FileText,
  Globe2,
  HelpCircle,
  Paperclip,
  Plus,
  Sparkles,
  X,
} from 'lucide-react';
import {
  type ClipboardEvent as ReactClipboardEvent,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  useEffect,
  useRef,
  useState,
} from 'react';
import { openUrl } from '@/lib/external';
import type { InferenceStatus, Surface, ThreadKind } from '@contracts/index';
import { useCompanyMentions } from '@/components/threads/company-mention-picker';
import {
  getIdeaSettings,
  getStartModel,
  importManualPortfolioEntities,
  isDesktopRuntime,
  listTrendArticles,
  onStartModelUpdated,
  startIdeaTrendRefresh,
  recordIdeaEvent,
  setIdeasEnabled,
  type StartModel as GuidedStartModel,
  type TrendArticle,
} from '@/lib/ipc';
import { parsePastedGrid, type PastedGrid } from '@/lib/paste';
import { errorMessage } from '@/lib/error-message';

export function StartScreen({
  desk,
  deskError,
  sample,
  onRefresh,
  onNavigate,
  onSkill,
  onCompany,
  onClaim,
  onReviewThread,
  onReviewSweep,
  onDocument,
  onCall,
  onDraftCall,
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
  desk?: DeskData;
  deskError?: string;
  sample?: boolean;
  onRefresh?: () => void;
  onNavigate?: (page: Page) => void;
  onCall?: (id: string) => void;
  onDraftCall?: () => void;
  onCompany?: (id: string) => void;
  onClaim?: (id: string) => void;
  onReviewThread?: (thread: ThreadSummary) => void;
  onReviewSweep?: (target: DeskReview) => void;
  onDocument?: (id: string) => void;
  onSkill?: (skill: SkillManifest) => void;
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
  const [pasteMode, setPasteMode] = useState(false);
  const [input, setInput] = useState('');
  const [verifyPrompt, setVerifyPrompt] = useState<string>();
  const [attachments, setAttachments] = useState<File[]>([]);
  const [deepResearch, setDeepResearch] = useState(false);
  const [threadKind, setThreadKind] = useState<ThreadKind>('view');
  const [attachmentError, setAttachmentError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [startModel, setStartModel] = useState<GuidedStartModel | null>(
    initialStartModel ?? null,
  );
  const [ideaAttempt, retryIdeas] = useState(0);
  const [ideaError, setIdeaError] = useState(false);
  const pending = !desk && !deskError && (loading || isDesktopRuntime());
  const ideasPending =
    !startModel && !ideaError && (loading || isDesktopRuntime());
  const [shownIdeas, setShownIdeas] = useState(2);
  const [ideaPage, setIdeaPage] = useState(0);
  const [whyIdeaId, setWhyIdeaId] = useState<string | null>(initialWhyIdeaId);
  const [moreWaysOpen, setMoreWaysOpen] = useState(initialMoreWaysOpen);
  const [watchlistOpen, setWatchlistOpen] = useState(false);
  const [watchlistText, setWatchlistText] = useState('');
  const [pastedGrid, setPastedGrid] = useState<PastedGrid | null>(null);
  const [attachmentChoice, setAttachmentChoice] = useState(false);
  const [newIdeasAvailable, setNewIdeasAvailable] = useState(
    initialNewIdeasAvailable,
  );
  const [newsList, setNewsList] = useState<{
    company: string;
    articles: TrendArticle[];
  } | null>(null);
  const [newsListError, setNewsListError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const ideasInteracting = useRef(false);
  const visibleIdeaIds = useRef<Set<string>>(new Set());
  const visitStartedAt = useRef(Math.floor(Date.now() / 1000));
  const scopedEntityId =
    guidedSurface?.kind === 'idea_sheet' ? guidedSurface.entityId : null;

  useEffect(() => {
    if (initialStartModel || loading) return;
    if (!isDesktopRuntime() || typeof getStartModel !== 'function') return;
    let active = true;
    setIdeaError(false);
    void getStartModel(ideaPage, scopedEntityId, visitStartedAt.current)
      .then(model => {
        if (active) setStartModel(model);
      })
      .catch(() => {
        if (active) setIdeaError(true);
      });
    return () => {
      active = false;
    };
  }, [
    ideaPage,
    initialStartModel,
    scopedEntityId,
    settingsRevision,
    loading,
    ideaAttempt,
  ]);

  useEffect(() => {
    if (initialStartModel || loading) return;
    if (!isDesktopRuntime() || scopedEntityId) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void onStartModelUpdated(() => {
      if (!active) return;
      if (ideasInteracting.current) {
        setNewIdeasAvailable(true);
        return;
      }
      void getStartModel(ideaPage, null, visitStartedAt.current)
        .then(model => {
          if (active) setStartModel(model);
        })
        .catch(() => undefined);
    })
      .then(next => {
        if (active) unlisten = next;
        else next();
      })
      .catch(() => undefined);
    void getIdeaSettings()
      .then(settings => {
        if (active && settings.refreshOnLaunch)
          return startIdeaTrendRefresh(false);
        return false;
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, [ideaPage, initialStartModel, scopedEntityId, loading]);

  useEffect(() => {
    if (guidedSurface?.kind === 'watchlist_editor') setWatchlistOpen(true);
    if (guidedSurface?.kind === 'paste_table') {
      setPasteMode(true);
      textareaRef.current?.focus();
    }
  }, [guidedSurface]);

  async function submit(event?: FormEvent, selectedPrompt?: string) {
    event?.preventDefault();
    const prompt = selectedPrompt ?? input.trim();
    if (
      !prompt &&
      attachments.length > 0 &&
      !pastedGrid &&
      threadKind !== 'surveillance'
    ) {
      setAttachmentChoice(true);
      return;
    }
    const normalized =
      prompt ||
      (pastedGrid
        ? 'Check these pasted figures against available evidence.'
        : '');
    if (
      (!normalized &&
        attachments.length === 0 &&
        threadKind !== 'surveillance') ||
      loading ||
      submitting
    )
      return;
    setSubmitting(true);
    try {
      await onStart(
        normalized,
        attachments,
        deepResearch,
        threadKind,
        pastedGrid,
      );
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
    if (incoming.some(file => !/\.(pdf|xlsx)$/iu.test(file.name))) {
      setAttachmentError(
        'Attach PDF source documents or XLSX portfolio workbooks.',
      );
      return;
    }
    if (incoming.some(file => file.size > 100 * 1024 * 1024)) {
      setAttachmentError('Each attachment must be 100 MB or smaller.');
      return;
    }
    setAttachmentError(null);
    setAttachments(current => {
      const next = [...current];
      for (const file of incoming) {
        if (
          !next.some(item => item.name === file.name && item.size === file.size)
        )
          next.push(file);
      }
      return next.slice(0, 8);
    });
  }

  function onKeyDown(event: ReactKeyboardEvent<HTMLTextAreaElement>) {
    if (mentions.keyDown(event)) return;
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
    setPasteMode(false);
    setAttachmentError(null);
  }

  async function saveWatchlist() {
    const names = watchlistText
      .split(/\r?\n/gu)
      .map(name => name.trim())
      .filter(Boolean);
    if (names.length === 0) return;
    setSubmitting(true);
    try {
      await importManualPortfolioEntities(names);
      onRefresh?.();
      setWatchlistText('');
      setWatchlistOpen(false);
      if (typeof getStartModel === 'function')
        setStartModel(
          await getStartModel(0, scopedEntityId, visitStartedAt.current),
        );
      setIdeaPage(0);
    } catch (watchlistError) {
      setAttachmentError(errorMessage(watchlistError));
    } finally {
      setSubmitting(false);
    }
  }

  const backendIdeas = startModel?.ideas.ideas ?? [];
  const ideasOff = startModel?.notice?.dismissKey === 'ideas-off';
  const suggestions = backendIdeas.filter(tile => tile.kind === 'idea');
  const visibleIdeas = suggestions.slice(0, shownIdeas);
  useEffect(() => {
    const next = new Set<string>();
    for (const tile of visibleIdeas) {
      if (tile.kind !== 'idea' || tile.idea.entity.sample) continue;
      next.add(tile.idea.id);
      if (!visibleIdeaIds.current.has(tile.idea.id)) {
        void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'shown').catch(
          () => undefined,
        );
      }
    }
    visibleIdeaIds.current = next;
  }, [backendIdeas, shownIdeas]);
  const ideaMixSubtitle = startModel?.sample.active
    ? 'Sample evidence'
    : startModel?.ideas.mix === 'sample'
      ? 'Sample companies'
      : startModel?.ideas.mix === 'work_only'
        ? 'From your work'
        : 'From public signals';
  const mentions = useCompanyMentions(input, (company, mentionContext) => {
    const next = `${input.slice(0, mentionContext.at)}@${company.name} ${input.slice(mentionContext.cursor)}`;
    const cursor = mentionContext.at + company.name.length + 2;
    setInput(next);
    window.requestAnimationFrame(() => {
      textareaRef.current?.focus();
      textareaRef.current?.setSelectionRange(cursor, cursor);
    });
  });

  function runBackendIdea(tile: GuidedStartModel['ideas']['ideas'][number]) {
    if (tile.kind === 'add_companies') {
      setWatchlistOpen(true);
      return;
    }
    if (tile.kind === 'paste_figures') {
      textareaRef.current?.focus();
      return;
    }
    if (tile.kind === 'create_report') {
      onOpenReport(null);
      return;
    }
    if (tile.idea.entity.sample && !startModel?.sample.active) {
      onOpenSample();
      return;
    }
    void recordIdeaEvent(tile.idea.id, tile.idea.entity.id, 'opened').catch(
      () => undefined,
    );
    if (
      tile.idea.primary.action.kind === 'open' &&
      tile.idea.primary.action.surface.kind === 'news_list'
    ) {
      setNewsListError(null);
      void listTrendArticles(tile.idea.entity.id)
        .then(articles => {
          setNewsList({ company: tile.idea.entity.name, articles });
        })
        .catch((newsError: unknown) =>
          setNewsListError(errorMessage(newsError)),
        );
      return;
    }
    if (
      tile.idea.primary.action.kind === 'open' &&
      tile.idea.primary.action.surface.kind === 'coverage'
    ) {
      setWhyIdeaId(tile.idea.id);
      return;
    }
    if (tile.idea.primary.action.kind === 'ask') {
      void submit(undefined, tile.idea.primary.action.text);
      return;
    }
    void submit(
      undefined,
      `Show what exists for ${tile.idea.entity.name} and suggest the next useful check.`,
    );
  }

  function openIdeaThread(tile: GuidedStartModel['ideas']['ideas'][number]) {
    if (tile.kind !== 'idea') return;
    if (
      tile.idea.primary.action.kind === 'open' &&
      tile.idea.primary.action.surface.kind === 'coverage'
    ) {
      void submit(
        undefined,
        `Show what exists for ${tile.idea.entity.name} and suggest the next useful check.`,
      );
      return;
    }
    runBackendIdea(tile);
  }

  function navigateIdeaGrid(event: ReactKeyboardEvent<HTMLElement>) {
    const buttons = Array.from(
      event.currentTarget.querySelectorAll<HTMLButtonElement>(
        '.company-idea-primary',
      ),
    );
    const current = buttons.findIndex(
      button => button === document.activeElement,
    );
    if (event.key === '?' && current >= 0) {
      const ideaId =
        buttons[current].closest<HTMLElement>('[data-idea-id]')?.dataset.ideaId;
      if (ideaId) {
        event.preventDefault();
        setWhyIdeaId(ideaId);
      }
      return;
    }
    const delta =
      event.key === 'ArrowLeft'
        ? -1
        : event.key === 'ArrowRight'
          ? 1
          : event.key === 'ArrowUp'
            ? -1
            : event.key === 'ArrowDown'
              ? 1
              : 0;
    if (!delta || current < 0) return;
    event.preventDefault();
    buttons[
      Math.max(0, Math.min(buttons.length - 1, current + delta))
    ]?.focus();
  }

  return (
    <div className="desk">
      <div className="desk-main">
        <div className="desk-compose-wrap">
          {mentions.picker}
          <form
            className="desk-composer"
            onSubmit={event => void submit(event)}
          >
            <textarea
              {...mentions.field}
              ref={textareaRef}
              autoFocus
              rows={1}
              value={input}
              onChange={event => {
                mentions.track(event);
                setInput(event.target.value);
                event.currentTarget.style.height = 'auto';
                event.currentTarget.style.height =
                  Math.min(event.currentTarget.scrollHeight, 180) + 'px';
              }}
              onKeyDown={onKeyDown}
              onPaste={onPaste}
              placeholder={
                loading
                  ? `Opening ${PRODUCT_NAME}…`
                  : pasteMode
                    ? 'Paste a table here with Ctrl V'
                    : 'Ask a question, paste a table, or type a command such as CHECK HFS'
              }
              aria-label="Start a new thread"
              disabled={loading || submitting}
            />
            {pastedGrid && (
              <div className="start-paste-token" role="status">
                <FileSpreadsheet />
                <strong>
                  Pasted table · {pastedGrid.columns} columns ×{' '}
                  {pastedGrid.rows} rows
                </strong>
                <span>Check these figures</span>
                <button
                  type="button"
                  aria-label="Remove pasted table"
                  onClick={() => setPastedGrid(null)}
                >
                  <X />
                </button>
              </div>
            )}
            {attachments.length > 0 && (
              <div className="start-attachments" aria-label="Attached files">
                {attachments.map(file => (
                  <span
                    className="start-attachment"
                    key={`${file.name}:${file.size}`}
                  >
                    {file.name.toLowerCase().endsWith('.pdf') ? (
                      <FileText />
                    ) : (
                      <FileSpreadsheet />
                    )}
                    <span>
                      <strong>{file.name}</strong>
                      <small>{formatFileSize(file.size)}</small>
                    </span>
                    <button
                      type="button"
                      aria-label={`Remove ${file.name}`}
                      disabled={submitting}
                      onClick={() =>
                        setAttachments(current =>
                          current.filter(item => item !== file),
                        )
                      }
                    >
                      <X />
                    </button>
                  </span>
                ))}
              </div>
            )}
            {attachmentError && (
              <p className="start-attachment-error" role="alert">
                {attachmentError}
              </p>
            )}
            <div className="desk-tools">
              <input
                ref={fileInputRef}
                hidden
                type="file"
                accept=".pdf,.xlsx,application/pdf,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                multiple
                tabIndex={-1}
                onChange={event => {
                  addAttachments(event.target.files);
                  event.currentTarget.value = '';
                }}
              />
              <Button
                disabled={loading || submitting}
                onClick={() => fileInputRef.current?.click()}
              >
                <Paperclip />
                Attach
              </Button>
              <Button
                aria-pressed={pasteMode}
                onClick={() => {
                  setPasteMode(!pasteMode);
                  textareaRef.current?.focus();
                }}
              >
                <Table2 />
                Paste table
              </Button>
              <Toggle
                label="Deep research"
                checked={deepResearch}
                onChange={setDeepResearch}
              />
              <button
                className="desk-more"
                type="button"
                aria-label="More ways"
                title="More ways"
                aria-controls={moreWaysOpen ? 'desk-more-actions' : undefined}
                aria-expanded={moreWaysOpen}
                onClick={() => setMoreWaysOpen(!moreWaysOpen)}
              >
                <Ellipsis />
              </button>
              <button
                className="desk-model"
                type="button"
                onClick={onOpenModel}
                title={inference.message}
              >
                <span
                  className="model-dot"
                  data-ready={inference.state === 'ready'}
                />
                <span>
                  {inference.model
                    ? `${inference.providerTier === 'cloud' ? 'Remote' : 'Local'} · ${inference.model}`
                    : 'Set up model'}
                </span>
                <ChevronDown />
              </button>
              <button
                className="start-send"
                type="submit"
                aria-label="Start thread"
                disabled={
                  (!input.trim() &&
                    attachments.length === 0 &&
                    !pastedGrid &&
                    threadKind !== 'surveillance') ||
                  loading ||
                  submitting
                }
              >
                <ArrowUp />
              </button>
            </div>
          </form>
        </div>
        <Starters
          onVerify={
            onReviewThread
              ? prompt => {
                  // An in-progress draft, paste or attachment belongs to the composer.
                  if (
                    input.trim() ||
                    pasteMode ||
                    pastedGrid ||
                    attachments.length
                  ) {
                    setInput(current =>
                      current.startsWith(prompt) ? current : prompt + current,
                    );
                    textareaRef.current?.focus();
                  } else {
                    setVerifyPrompt(prompt);
                  }
                }
              : undefined
          }
          onSkill={onSkill}
          onDraftCall={onDraftCall}
          onCompose={prompt => {
            setInput(prompt);
            textareaRef.current?.focus();
          }}
        />
        {verifyPrompt && onReviewThread && (
          <VerifyClaim
            onThread={onReviewThread}
            onClose={() => setVerifyPrompt(undefined)}
            onCompose={() => {
              setInput(verifyPrompt);
              setVerifyPrompt(undefined);
              requestAnimationFrame(() => textareaRef.current?.focus());
            }}
          />
        )}
        {attachmentChoice && (
          <div
            className="attachment-intent-chooser"
            role="dialog"
            aria-label="Choose what to do with attachments"
          >
            <strong>What should {PRODUCT_NAME} do with these files?</strong>
            {[
              'Summarise these files',
              'Check the figures in these files',
              'Ask a question about them',
            ].map(choice => (
              <button
                type="button"
                key={choice}
                onClick={() => void submit(undefined, choice)}
              >
                {choice}
                <ArrowRight />
              </button>
            ))}
          </div>
        )}
        {moreWaysOpen && (
          <section
            id="desk-more-actions"
            className="start-more-ways"
            aria-label="More ways to start"
          >
            {startModel?.resume && (
              <button
                className="desk-resume"
                type="button"
                onClick={() => onResume(startModel.resume!.threadId)}
              >
                <span className="type-mono-meta">Continue</span>
                {startModel.resume.title}
                <ArrowRight />
              </button>
            )}
            <div className="start-more-actions">
              <button
                type="button"
                onClick={() => {
                  setPasteMode(true);
                  textareaRef.current?.focus();
                }}
              >
                <FileSpreadsheet />
                <span>
                  <strong>Paste figures</strong>
                  <small>Check a table</small>
                </span>
              </button>
              <button type="button" onClick={() => setWatchlistOpen(true)}>
                <Plus />
                <span>
                  <strong>Add companies</strong>
                  <small>No workbook needed</small>
                </span>
              </button>
              <button type="button" onClick={() => onOpenReport(null)}>
                <FileText />
                <span>
                  <strong>Create a report</strong>
                  <small>Choose depth and format</small>
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setDeepResearch(true);
                  setInput('Research this market: ');
                  textareaRef.current?.focus();
                }}
              >
                <Globe2 />
                <span>
                  <strong>Research a market</strong>
                  <small>Use public sources</small>
                </span>
              </button>
              {!startModel?.sample.active && (
                <button type="button" onClick={onOpenSample}>
                  <Sparkles />
                  <span>
                    <strong>Explore the sample</strong>
                    <small>Fictional data</small>
                  </span>
                </button>
              )}
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
              >
                <Paperclip />
                <span>
                  <strong>Attach files</strong>
                  <small>PDF or workbook</small>
                </span>
              </button>
            </div>
            <div
              className="start-mode-options"
              role="group"
              aria-label="Analysis mode"
            >
              {(
                [
                  ['view', 'Question'],
                  ['surveillance', 'Surveillance'],
                  ['review', 'Review'],
                ] as const
              ).map(([kind, label]) => (
                <button
                  type="button"
                  key={kind}
                  className={threadKind === kind ? 'active' : undefined}
                  onClick={() => setThreadKind(kind)}
                >
                  {label}
                </button>
              ))}

              <button type="button" onClick={onOpenGuide}>
                <HelpCircle /> Guide
              </button>
            </div>
            <button
              className="availability-strip"
              type="button"
              onClick={onOpenSources}
              aria-label={`${PRODUCT_NAME} can reach`}
            >
              <span>
                <Database />
                <strong>Local</strong>
                <small>
                  {startModel
                    ? `${startModel.availability.entityCount} companies · ${startModel.availability.factCount} facts · ${startModel.availability.documentCount} documents`
                    : 'Local workspace'}
                </small>
              </span>
              <span>
                <Globe2 />
                <strong>Public</strong>
                <small>
                  {startModel?.availability.offline
                    ? 'Cached only · offline'
                    : 'Configured sources'}
                </small>
              </span>
              <span>
                <Sparkles />
                <strong>Model</strong>
                <small>
                  {inference.state === 'ready'
                    ? (inference.model ?? 'Ready')
                    : 'Needs setup'}
                </small>
              </span>
            </button>
          </section>
        )}
        {watchlistOpen && (
          <section
            className="start-watchlist"
            role="dialog"
            aria-label="Watchlist"
          >
            <header>
              <div>
                <strong>Watchlist</strong>
                <small>
                  One company per line. Saving does not wait for identity
                  matching.
                </small>
              </div>
              <button
                type="button"
                aria-label="Close watchlist"
                onClick={() => setWatchlistOpen(false)}
              >
                <X />
              </button>
            </header>
            <textarea
              value={watchlistText}
              onChange={event => setWatchlistText(event.target.value)}
              rows={5}
              placeholder={'Al Noor Cement\nGulf Bulk Logistics\nNajd Retail'}
            />
            <footer>
              <button type="button" onClick={() => setWatchlistOpen(false)}>
                Cancel
              </button>
              <button
                type="button"
                disabled={submitting || !watchlistText.trim()}
                onClick={() => void saveWatchlist()}
              >
                Save companies
              </button>
            </footer>
          </section>
        )}
        {scopedEntityId && (
          <p className="desk-quiet">
            Showing related companies from local evidence.
          </p>
        )}
        <Changes
          data={desk}
          pending={pending}
          error={deskError}
          onRefresh={onRefresh}
          onSample={onOpenSample}
          sample={sample ?? Boolean(startModel?.sample.active)}
          onSelect={item => {
            if (item.id.startsWith('workflow/'))
              reviewWorkflow(item.id.slice(9));
            else if (item.id.startsWith('tracked/') && onClaim)
              onClaim(item.id.slice(8));
            else if (item.id.startsWith('tracked/')) onNavigate?.('Claims');
            else if (
              item.kind === 'document' &&
              item.id.startsWith('Local/') &&
              onDocument
            )
              onDocument(item.id.slice(6));
            else if (item.kind === 'call') onCall?.(item.id.slice(5));
            else if (
              item.review &&
              onReviewSweep &&
              (item.kind === 'finding' || !item.threadId)
            )
              onReviewSweep({ ...item.review, at: item.at });
            else if (item.threadId) onResume(item.threadId);
            else if (item.companyId && onCompany) onCompany(item.companyId);
            else if (item.companyId)
              void submit(
                undefined,
                `Show available evidence for ${item.title}.`,
              );
            else onOpenSources();
          }}
        />
      </div>
      <aside className="desk-rail">
        <WatchlistCard
          data={desk}
          error={deskError}
          pending={pending}
          onAdd={() => setWatchlistOpen(true)}
          onOpen={() => onNavigate?.('Watchlist')}
          onAsk={(name, id) =>
            onCompany
              ? onCompany(id)
              : void submit(undefined, `Show available evidence for ${name}.`)
          }
        />
        <TonightCard
          data={desk}
          error={deskError}
          pending={pending}
          onPlans={() => onNavigate?.('Calls')}
          onResume={(id, kind) => {
            if (kind === 'call') onCall?.(id);
            else if (kind === 'workflow')
              window.dispatchEvent(
                new CustomEvent('workflow-open', {
                  detail: { workflowId: id },
                }),
              );
            else onResume(id);
          }}
        />
        <section
          className="desk-card desk-ideas"
          aria-label="Companies to look at"
          onPointerEnter={() => {
            ideasInteracting.current = true;
          }}
          onPointerLeave={() => {
            ideasInteracting.current = false;
          }}
          onFocusCapture={() => {
            ideasInteracting.current = true;
          }}
          onKeyDownCapture={navigateIdeaGrid}
          onBlurCapture={event => {
            if (
              !event.currentTarget.contains(event.relatedTarget as Node | null)
            )
              ideasInteracting.current = false;
          }}
        >
          {ideasPending ? (
            <>
              <header>
                <h2>Worth a look</h2>
              </header>
              <DeskPlaceholder label="Loading local signals" rows={6} />
            </>
          ) : ideaError ? (
            <>
              <header>
                <h2>Worth a look</h2>
              </header>
              <p role="alert">Couldn’t load local signals.</p>
              <button
                type="button"
                className="desk-link"
                onClick={() => retryIdeas(n => n + 1)}
              >
                Retry signals
              </button>
            </>
          ) : ideasOff ? (
            <button
              className="ideas-off-row"
              type="button"
              onClick={() => {
                void setIdeasEnabled(true)
                  .then(() =>
                    getStartModel(0, scopedEntityId, visitStartedAt.current),
                  )
                  .then(model => {
                    setStartModel(model);
                    setIdeaPage(0);
                  });
              }}
            >
              Ideas are off <span>Turn on</span>
            </button>
          ) : (
            <>
              <header>
                <h2>Worth a look</h2>
                <button
                  type="button"
                  aria-label="Why these?"
                  aria-expanded={whyIdeaId === '__section'}
                  onClick={() =>
                    setWhyIdeaId(whyIdeaId === '__section' ? null : '__section')
                  }
                >
                  <small>{ideaMixSubtitle}</small>
                </button>
              </header>
              {newIdeasAvailable && (
                <button
                  type="button"
                  className="desk-link"
                  onClick={() => {
                    void getStartModel(0, null, visitStartedAt.current).then(
                      model => {
                        setStartModel(model);
                        setIdeaPage(0);
                        setNewIdeasAvailable(false);
                      },
                    );
                  }}
                >
                  New ideas available
                </button>
              )}
              {whyIdeaId === '__section' && (
                <div className="idea-why-section">
                  Ideas use fresh local evidence and cached trend snapshots.
                  Your history and scores stay on this device.
                  {startModel?.ideas.sourcesAsOf.length
                    ? ` Sources: ${startModel.ideas.sourcesAsOf.map(source => source.source).join(', ')}.`
                    : ''}
                  <button type="button" onClick={onOpenIdeasSettings}>
                    Settings
                  </button>
                </div>
              )}
              <div className="company-idea-grid">
                {visibleIdeas.map(tile => (
                  <article
                    className="company-idea-card"
                    data-idea-id={tile.idea.id}
                    key={tile.idea.id}
                  >
                    <button
                      className="company-idea-primary"
                      type="button"
                      onClick={() => runBackendIdea(tile)}
                    >
                      <strong>{tile.idea.entity.name}</strong>
                      <span>
                        {tile.idea.reason
                          .map(part =>
                            part.kind === 'text' ? part.text : part.name,
                          )
                          .join(' ')}
                      </span>
                      <small className="type-mono-meta">
                        {[
                          ...new Set(
                            tile.idea.why.map(reason => reason.source),
                          ),
                        ].join(' · ') || tile.idea.badge.replaceAll('_', ' ')}
                      </small>
                    </button>
                    <button
                      className="company-idea-menu"
                      type="button"
                      aria-expanded={whyIdeaId === tile.idea.id}
                      aria-label={`Why ${tile.idea.entity.name}`}
                      onClick={() => {
                        setWhyIdeaId(
                          whyIdeaId === tile.idea.id ? null : tile.idea.id,
                        );
                        void recordIdeaEvent(
                          tile.idea.id,
                          tile.idea.entity.id,
                          'why_opened',
                        ).catch(() => undefined);
                      }}
                    >
                      •••
                    </button>
                    {whyIdeaId === tile.idea.id && (
                      <div className="company-idea-why">
                        {tile.idea.why.map(reason => (
                          <p key={`${reason.family}:${reason.asOf}`}>
                            <strong>{reason.family}</strong>
                            {reason.text}
                            <small>
                              {reason.source} ·{' '}
                              {new Date(
                                reason.asOf * 1000,
                              ).toLocaleDateString()}
                              {reason.private ? ' · stays on this device' : ''}
                            </small>
                          </p>
                        ))}
                        <div>
                          <button
                            type="button"
                            onClick={() => {
                              void recordIdeaEvent(
                                tile.idea.id,
                                tile.idea.entity.id,
                                'dismissed',
                              ).then(() =>
                                getStartModel(
                                  ideaPage,
                                  scopedEntityId,
                                  visitStartedAt.current,
                                ).then(setStartModel),
                              );
                              setWhyIdeaId(null);
                            }}
                          >
                            Not interested
                          </button>
                          <button
                            type="button"
                            onClick={() => openIdeaThread(tile)}
                          >
                            Open in a new thread
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              void recordIdeaEvent(
                                tile.idea.id,
                                tile.idea.entity.id,
                                'followed',
                              ).then(() =>
                                getStartModel(
                                  ideaPage,
                                  scopedEntityId,
                                  visitStartedAt.current,
                                ).then(setStartModel),
                              );
                              setWhyIdeaId(null);
                            }}
                          >
                            Add to companies I follow
                          </button>
                        </div>
                      </div>
                    )}
                  </article>
                ))}
                {!visibleIdeas.length && (
                  <p>No new signals in local evidence.</p>
                )}
              </div>
              {shownIdeas < suggestions.length ? (
                <button
                  className="more-ideas"
                  type="button"
                  onClick={() => setShownIdeas(total => total + 2)}
                >
                  More ideas <ArrowRight />
                </button>
              ) : (
                startModel?.ideas.hasMore && (
                  <button
                    className="more-ideas"
                    type="button"
                    onClick={() => {
                      setShownIdeas(2);
                      setIdeaPage(page => page + 1);
                    }}
                  >
                    More ideas <ArrowRight />
                  </button>
                )
              )}
              {startModel && !startModel.ideas.hasMore && ideaPage > 0 && (
                <span className="more-ideas done">That's all for now</span>
              )}
            </>
          )}
        </section>
        {newsListError && (
          <p className="start-attachment-error" role="alert">
            {newsListError}
          </p>
        )}
        {newsList && (
          <section
            className="trend-news-list"
            role="dialog"
            aria-label={`News for ${newsList.company}`}
          >
            <header>
              <div>
                <small>Cached public news</small>
                <strong>{newsList.company}</strong>
              </div>
              <button
                type="button"
                aria-label="Close news list"
                onClick={() => setNewsList(null)}
              >
                <X />
              </button>
            </header>
            <ol>
              {newsList.articles.map(article => (
                <li key={`${article.snapshotSha256}:${article.url}`}>
                  <button
                    type="button"
                    onClick={() => void openUrl(article.url)}
                  >
                    <strong>{article.title}</strong>
                    <span>
                      {[
                        article.domain,
                        article.sourceCountry,
                        article.publishedAt
                          ? new Date(
                              article.publishedAt * 1000,
                            ).toLocaleDateString()
                          : null,
                      ]
                        .filter(Boolean)
                        .join(' · ')}
                    </span>
                  </button>
                </li>
              ))}
            </ol>
            <footer>
              Article discovery: GDELT DOC 2.0 · cached snapshot{' '}
              {newsList.articles[0]?.snapshotSha256.slice(0, 10) ??
                'unavailable'}
            </footer>
          </section>
        )}
      </aside>
    </div>
  );
}

export function formatFileSize(bytes: number) {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
