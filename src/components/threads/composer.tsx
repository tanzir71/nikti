import { PRODUCT_NAME, appEvent } from '@/brand';
import {
  FileSpreadsheet,
  FileText,
  Paperclip,
  ArrowUp,
  Square,
  X,
} from 'lucide-react';
import {
  type ClipboardEvent as ReactClipboardEvent,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import type {
  EntityCandidate,
  FollowUp,
  RoutedInput,
  SkillManifest,
  SubjectState,
  ThreadContextView,
  ThreadSummary,
} from '@contracts/index';

import {
  getThreadContext,
  importPastedTable,
  importPortfolioWorkbook,
  importThreadPdf,
  isDesktopRuntime,
  listSkills,
  recordFollowUpEvent,
  routeInput,
  runFollowUp,
  setThreadContextPins,
} from '@/lib/ipc';
import { parsePastedGrid } from '@/lib/paste';
import {
  companyMentionPattern,
  useCompanyMentions,
} from './company-mention-picker';
import { extractPdfText } from '@/lib/pdf';
import { dispatchOutcome } from '@/components/follow-ups/follow-up-bar';
import { ContextChip } from './context-chip';
import { ClarifySurface } from './clarify-surface';
import { useThreadDraft, type createThreadDrafts } from './use-thread-draft';
import { Toggle } from '@/ui/controls';

interface ComposerProps {
  drafts?: ReturnType<typeof createThreadDrafts>;
  thread: ThreadSummary;
  onEntry: (
    input: string,
    enteredAt: number,
    deepResearch: boolean,
  ) => Promise<void>;
  responding: boolean;
  onCancel: () => void;
  suggestedFollowUp?: FollowUp | null;
  contextKey?: string | null;
}

export function Composer(props: ComposerProps) {
  const state = useThreadDraft(props.thread.id, props.drafts);
  return <ThreadEditor key={props.thread.id} {...props} state={state} />;
}

function ThreadEditor({
  thread,
  onEntry,
  responding,
  onCancel,
  suggestedFollowUp = null,
  contextKey = null,
  state,
}: ComposerProps & { state: ReturnType<typeof useThreadDraft> }) {
  const {
    draft,
    setInput,
    setAttachments,
    setDeepResearch,
    setPasteMode,
    setPastedGrid,
    setPasteAction,
    setSubmitting,
    setComposerError,
    setPickedCompanies,
    sent,
  } = state;
  const {
    input,
    attachments,
    deepResearch,
    pasteMode,
    pastedGrid,
    pasteAction,
    submitting,
    composerError,
    pickedCompanies,
  } = draft;
  const [skills, setSkills] = useState<SkillManifest[]>([]);
  const [slashIndex, setSlashIndex] = useState(0);
  const [routePreview, setRoutePreview] = useState<RoutedInput | null>(null);
  const entityMentions = pickedCompanies.filter(item =>
    companyMentionPattern(item.name).test(input),
  );
  const [dismissedSuggestionId, setDismissedSuggestionId] = useState<
    string | null
  >(null);
  const [threadContext, setThreadContext] = useState<ThreadContextView | null>(
    null,
  );
  const [clarification, setClarification] = useState<{
    suggestion?: string;
    candidates?: EntityCandidate[];
    revision: number;
  }>();
  const [focused, setFocused] = useState(false);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    const field = textarea.current;
    if (!field) return;
    field.style.height = '';
    if (input) field.style.height = Math.min(field.scrollHeight, 240) + 'px';
  }, [input]);
  const ghostFollowUp =
    !input &&
    !attachments.length &&
    !pastedGrid &&
    suggestedFollowUp?.id !== dismissedSuggestionId
      ? suggestedFollowUp
      : null;

  useEffect(() => setDismissedSuggestionId(null), [suggestedFollowUp?.id]);

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    void getThreadContext(thread.id)
      .then(context => {
        if (!active) return;
        setThreadContext(context);
        if (context.latestResolution?.routeHint.kind === 'clarify') {
          setClarification(current => current ?? { revision: 0 });
        }
      })
      .catch(() => {
        if (active) setThreadContext(null);
      });
    return () => {
      active = false;
    };
  }, [contextKey, thread.id]);

  useEffect(() => {
    function prefill(event: Event) {
      const prompt = (event as CustomEvent<unknown>).detail;
      if (typeof prompt !== 'string') return;
      setInput(prompt);
      window.requestAnimationFrame(() => {
        textarea.current?.focus();
        textarea.current?.setSelectionRange(prompt.length, prompt.length);
      });
    }
    window.addEventListener(appEvent('prefill-composer'), prefill);
    const openAttachment = () => fileInput.current?.click();
    const openPasteTable = () => {
      setPasteMode(true);
      window.requestAnimationFrame(() => textarea.current?.focus());
    };
    window.addEventListener(appEvent('open-attachment'), openAttachment);
    window.addEventListener(appEvent('open-paste-table'), openPasteTable);
    const openClarify = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          threadId?: string;
          suggestion?: string;
          candidates?: EntityCandidate[];
        }>
      ).detail;
      if (detail?.threadId && detail.threadId !== thread.id) return;
      setClarification(current => ({
        suggestion: detail?.suggestion,
        candidates: detail?.candidates,
        revision: (current?.revision ?? 0) + 1,
      }));
    };
    window.addEventListener(appEvent('open-clarify'), openClarify);
    return () => {
      window.removeEventListener(appEvent('prefill-composer'), prefill);
      window.removeEventListener(appEvent('open-attachment'), openAttachment);
      window.removeEventListener(appEvent('open-paste-table'), openPasteTable);
      window.removeEventListener(appEvent('open-clarify'), openClarify);
    };
  }, [thread.id, setInput, setPasteMode]);

  async function updatePins(pins: SubjectState) {
    if (!isDesktopRuntime()) return;
    try {
      setThreadContext(await setThreadContextPins(thread.id, pins));
    } catch (error) {
      setComposerError(errorText(error));
    }
  }

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    void listSkills()
      .then(items => {
        if (active) setSkills(items ?? []);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const slashContext = useMemo(() => {
    const cursor = textarea.current?.selectionStart ?? input.length;
    const lineStart = input.lastIndexOf('\n', Math.max(0, cursor - 1)) + 1;
    const fragment = input.slice(lineStart, cursor);
    if (!fragment.startsWith('/')) return null;
    return {
      lineStart,
      cursor,
      query: fragment.slice(1).trim().toLocaleLowerCase(),
    };
  }, [input]);
  const slashSkills = useMemo(() => {
    if (!slashContext) return [];
    const terms = slashContext.query.split(/\s+/u).filter(Boolean);
    return skills
      .filter(skill => {
        const haystack =
          `${skill.title} ${skill.description} ${skill.keywords.join(' ')}`.toLocaleLowerCase();
        return terms.every(term => haystack.includes(term));
      })
      .slice(0, 8);
  }, [skills, slashContext]);

  useEffect(() => setSlashIndex(0), [slashContext?.query]);

  useEffect(() => {
    if (!isDesktopRuntime() || !input.trim() || slashContext) {
      setRoutePreview(null);
      return;
    }
    let active = true;
    const timer = window.setTimeout(() => {
      void routeInput(thread.id, input)
        .then(preview => {
          if (active) setRoutePreview(preview);
        })
        .catch(() => {
          if (active) setRoutePreview(null);
        });
    }, 150);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [input, slashContext, thread.id]);

  function insertSkill(skill: SkillManifest) {
    if (!slashContext) return;
    const command = `/${skill.id} `;
    const next = `${input.slice(0, slashContext.lineStart)}${command}${input.slice(slashContext.cursor)}`;
    const cursor = slashContext.lineStart + command.length;
    setInput(next);
    window.requestAnimationFrame(() => {
      textarea.current?.focus();
      textarea.current?.setSelectionRange(cursor, cursor);
    });
  }

  async function submit(event?: FormEvent) {
    event?.preventDefault();
    const message =
      input.trim() ||
      (pastedGrid
        ? pasteAction === 'check'
          ? 'Check these pasted figures against the evidence available for this thread.'
          : 'Use this pasted table as analyst-provided data for this thread.'
        : attachments.length > 0
          ? 'Review the attached files and summarize the available evidence.'
          : '');
    if (!message || submitting || responding) return;
    const enteredAt = performance.now();
    setSubmitting(true);
    setComposerError(null);
    try {
      for (const attachment of attachments.filter(file =>
        file.name.toLowerCase().endsWith('.xlsx'),
      )) {
        const bytes = Array.from(
          new Uint8Array(await attachment.arrayBuffer()),
        );
        await importPortfolioWorkbook(attachment.name, bytes);
      }
      for (const attachment of attachments.filter(file =>
        file.name.toLowerCase().endsWith('.pdf'),
      )) {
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
      if (pastedGrid) {
        await importPastedTable(thread.id, pastedGrid.raw, pastedGrid.cells);
      }
      await onEntry(message, enteredAt, deepResearch);
      setClarification(undefined);
      sent(draft);
      if (textarea.current && textarea.current.value === draft.input) {
        textarea.current.style.height = '';
        textarea.current.focus();
      }
    } catch (entryError) {
      setComposerError(errorText(entryError));
    } finally {
      setSubmitting(false);
    }
  }

  const mentions = useCompanyMentions(
    input,
    (company, mentionContext) => {
      const next = `${input.slice(0, mentionContext.at)}@${company.name} ${input.slice(mentionContext.cursor)}`;
      const cursor = mentionContext.at + company.name.length + 2;
      setInput(next);
      setPickedCompanies(current =>
        current.some(item => item.id === company.id)
          ? current
          : [...current, company],
      );
      window.requestAnimationFrame(() => {
        textarea.current?.focus();
        textarea.current?.setSelectionRange(cursor, cursor);
      });
    },
    Boolean(slashContext),
  );

  function removeMention(company: { id: string; name: string }) {
    setInput(current =>
      current.replace(companyMentionPattern(company.name), ''),
    );
    setPickedCompanies(current =>
      current.filter(item => item.id !== company.id),
    );
    textarea.current?.focus();
  }

  function onPaste(event: ReactClipboardEvent<HTMLTextAreaElement>) {
    const parsed = parsePastedGrid(event.clipboardData);
    if (!parsed) return;
    event.preventDefault();
    setPastedGrid(parsed);
    setPasteMode(true);
    setPasteAction('check');
    setComposerError(null);
  }

  function addComposerAttachments(files: FileList | null) {
    if (!files) return;
    const incoming = Array.from(files);
    if (incoming.some(file => !/\.(pdf|xlsx)$/iu.test(file.name))) {
      setComposerError(
        'Attach PDF source documents or XLSX portfolio workbooks.',
      );
      return;
    }
    if (incoming.some(file => file.size > 100 * 1024 * 1024)) {
      setComposerError('Each attachment must be 100 MB or smaller.');
      return;
    }
    setComposerError(null);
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
    if (event.nativeEvent.isComposing || mentions.keyDown(event)) return;
    if (slashContext && slashSkills.length > 0) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        setSlashIndex(
          current =>
            (current +
              (event.key === 'ArrowDown' ? 1 : -1) +
              slashSkills.length) %
            slashSkills.length,
        );
        return;
      }
      if (event.key === 'Escape') {
        event.preventDefault();
        setInput(
          `${input.slice(0, slashContext.lineStart)}${input.slice(slashContext.cursor)}`,
        );
        return;
      }
      if (event.key === 'Enter' && !event.shiftKey) {
        event.preventDefault();
        insertSkill(slashSkills[slashIndex] ?? slashSkills[0]);
        return;
      }
    }
    if (ghostFollowUp && event.key === 'Tab' && !event.shiftKey && !pasteMode) {
      event.preventDefault();
      if (ghostFollowUp.action.kind === 'ask') {
        setInput(ghostFollowUp.action.text);
        if (isDesktopRuntime()) {
          void recordFollowUpEvent(ghostFollowUp.id, 'edited', thread.id).catch(
            () => undefined,
          );
        }
      } else if (isDesktopRuntime()) {
        void recordFollowUpEvent(ghostFollowUp.id, 'clicked', thread.id)
          .then(() => runFollowUp(thread.id, ghostFollowUp.id))
          .then(outcome => dispatchOutcome(outcome, thread.id, ghostFollowUp))
          .catch((error: unknown) => setComposerError(errorText(error)));
      }
      return;
    }
    if (ghostFollowUp && event.key === 'Escape') {
      event.preventDefault();
      setDismissedSuggestionId(ghostFollowUp.id);
      if (isDesktopRuntime()) {
        void recordFollowUpEvent(
          ghostFollowUp.id,
          'dismissed',
          thread.id,
        ).catch(() => undefined);
      }
      return;
    }
    if (routePreview && event.key === 'Escape') {
      event.preventDefault();
      setRoutePreview(null);
      return;
    }
    if (routePreview?.route === 'terminal' && event.key === 'Tab') {
      event.preventDefault();
      setInput(routePreview.parsed.canonicalText);
      setRoutePreview(null);
      return;
    }
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void submit();
    }
  }

  return (
    <div className="composer-wrap">
      {composerError && (
        <div className="composer-error" role="alert">
          {composerError}
        </div>
      )}
      {threadContext && (
        <ContextChip
          context={threadContext}
          onPinsChange={pins => void updatePins(pins)}
        />
      )}
      {clarification && (
        <ClarifySurface
          key={clarification.revision}
          context={threadContext}
          suggestion={clarification.suggestion}
          candidates={clarification.candidates}
          hasDraft={Boolean(input.trim())}
          onClose={() => {
            setClarification(undefined);
            textarea.current?.focus();
          }}
          onUse={question => {
            setInput(question);
            setClarification(undefined);
            window.requestAnimationFrame(() => textarea.current?.focus());
          }}
        />
      )}
      {slashContext && slashSkills.length > 0 && (
        <div className="composer-slash-menu" role="listbox" aria-label="Skills">
          {slashSkills.map((skill, index) => (
            <button
              type="button"
              role="option"
              aria-selected={index === slashIndex}
              className={index === slashIndex ? 'active' : undefined}
              key={skill.id}
              onMouseDown={event => event.preventDefault()}
              onClick={() => insertSkill(skill)}
            >
              <span>
                <strong>/{skill.id}</strong>
                <small>
                  {skill.params.length > 0
                    ? skill.params
                        .map(
                          param => `${param.label}${param.required ? '*' : ''}`,
                        )
                        .join(' · ')
                    : skill.description}
                </small>
              </span>
              <em>{skill.outputs.join(' · ')}</em>
            </button>
          ))}
        </div>
      )}
      {routePreview && (
        <div className="composer-route-preview" role="status">
          <span>→</span>
          <strong>{routePreviewLabel(routePreview)}</strong>
          <small>
            {routePreview.route === 'terminal'
              ? 'Tab accepts · Esc dismisses'
              : 'Esc dismisses'}
          </small>
        </div>
      )}
      {mentions.picker}
      <form className="composer" onSubmit={event => void submit(event)}>
        <textarea
          {...mentions.field}
          ref={textarea}
          rows={1}
          onFocus={() => setFocused(true)}
          onBlur={() => {
            mentions.field.onBlur();
            setFocused(false);
          }}
          value={input}
          onChange={event => {
            mentions.track(event);
            setInput(event.target.value);
          }}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          placeholder={
            pasteMode
              ? 'Paste a table here to check its figures…'
              : focused && ghostFollowUp
                ? ghostFollowUp.label
                : 'Ask a follow-up, or type @ to add a company'
          }
          aria-label="Thread composer"
        />
        <button
          className="composer-attach"
          type="button"
          aria-label="Attach"
          title="Attach a PDF or workbook"
          disabled={submitting}
          onClick={() => fileInput.current?.click()}
        >
          <Paperclip />
        </button>
        <button
          className={responding ? 'composer-send stop' : 'composer-send'}
          type={responding ? 'button' : 'submit'}
          disabled={
            !responding &&
            ((!input.trim() && attachments.length === 0 && !pastedGrid) ||
              submitting)
          }
          aria-label={responding ? 'Stop generating' : 'Send message'}
          onClick={responding ? onCancel : undefined}
        >
          {responding ? <Square /> : <ArrowUp />}
        </button>
        {attachments.length > 0 && (
          <div className="composer-attachments" aria-label="Attached files">
            {attachments.map(file => (
              <span key={`${file.name}:${file.size}`}>
                {file.name.toLowerCase().endsWith('.pdf') ? (
                  <FileText />
                ) : (
                  <FileSpreadsheet />
                )}
                <strong>{file.name}</strong>
                <button
                  type="button"
                  aria-label={`Remove ${file.name}`}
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
        {pastedGrid && (
          <div className="composer-paste-token" role="status">
            <FileSpreadsheet />
            <strong>
              Pasted table · {pastedGrid.columns} columns × {pastedGrid.rows}{' '}
              rows
            </strong>
            <label>
              <input
                type="radio"
                checked={pasteAction === 'check'}
                onChange={() => setPasteAction('check')}
              />
              Check these figures
            </label>
            <label>
              <input
                type="radio"
                checked={pasteAction === 'use'}
                onChange={() => setPasteAction('use')}
              />
              Use as thread data
            </label>
            <button
              type="button"
              onClick={() => {
                setInput(
                  current =>
                    `${current}${current ? '\n' : ''}${pastedGrid.raw}`,
                );
                setPastedGrid(null);
                setPasteMode(false);
              }}
            >
              Paste as plain text
            </button>
            <button
              type="button"
              aria-label="Remove pasted table"
              onClick={() => {
                setPastedGrid(null);
                setPasteMode(false);
              }}
            >
              <X />
            </button>
          </div>
        )}
        {entityMentions.length > 0 && (
          <div
            className="composer-entity-mentions"
            aria-label="Selected companies"
          >
            {entityMentions.map(entity => (
              <span key={entity.id}>
                @ {entity.name}
                <button
                  type="button"
                  aria-label={`Remove ${entity.name}`}
                  onClick={() => removeMention(entity)}
                >
                  <X />
                </button>
              </span>
            ))}
          </div>
        )}
        <div className="composer-hint">
          <input
            ref={fileInput}
            type="file"
            accept=".pdf,.xlsx,application/pdf,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            multiple
            tabIndex={-1}
            onChange={event => {
              addComposerAttachments(event.target.files);
              event.currentTarget.value = '';
            }}
          />
          <Toggle
            label="Deep research"
            checked={deepResearch}
            disabled={submitting}
            onChange={setDeepResearch}
            title="Search more evidence cards and document chunks for this question."
          />
          {pasteMode && (
            <span className="composer-paste-mode" role="status">
              {PRODUCT_NAME} keeps the original values when you paste a table.
            </span>
          )}
          {ghostFollowUp && (
            <span className="composer-ghost-hint">
              <kbd>Tab</kbd> use suggestion · <kbd>Esc</kbd> dismiss
            </span>
          )}
          <span className="composer-key-hint">
            <kbd>Enter</kbd> send
          </span>
          <span className="composer-key-hint">
            <kbd>⇧ Enter</kbd> new line
          </span>
        </div>
      </form>
    </div>
  );
}

function errorText(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}

function routePreviewLabel(route: RoutedInput) {
  if (route.route === 'terminal') return route.parsed.canonicalText;
  if (route.route === 'skill')
    return `/${route.plan.skillId} · ${route.plan.summary}`;
  if (route.route === 'skill_choice')
    return `Choose a skill · ${route.selection.alternatives.slice(0, 3).join(' · ')}`;
  if (route.route === 'surveillance') return `Surveillance · ${route.action}`;
  if (route.route === 'coverage')
    return `Saudi data coverage · ${route.card.datasetCount} datasets`;
  if (route.route === 'dataset')
    return `Official dataset · ${route.hit.dataset.titleEn ?? route.hit.dataset.titleAr ?? route.hit.dataset.nativeId}`;
  if (route.route === 'dataset_choice')
    return `Choose a dataset · ${route.hits.length} matches`;
  const parts = [
    route.frame.intent,
    ...route.frame.entities,
    ...route.frame.metrics,
    ...route.frame.periods,
    ...route.frame.sources,
  ];
  return parts.join(' · ');
}
