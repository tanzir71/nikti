import { ArrowRight, Boxes, ChevronDown, Command, Send, Sparkles } from 'lucide-react';
import { type FormEvent, type KeyboardEvent as ReactKeyboardEvent, useEffect, useRef, useState } from 'react';
import type { ThreadSummary } from '@contracts/index';
import { toCommandPreview, terminalSymbol, type CommandPreview } from '@/lib/commands';
import { isDesktopRuntime, parseTerminalCommand } from '@/lib/ipc';
import { errorMessage } from '@/features/shared/utils';

export function Composer({
  thread,
  onEntry,
}: {
  thread: ThreadSummary;
  onEntry: (
    input: string,
    preview: CommandPreview,
    enteredAt: number,
  ) => Promise<void>;
}) {
  const [input, setInput] = useState('');
  const [preview, setPreview] = useState<CommandPreview | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [composerError, setComposerError] = useState<string | null>(null);
  const textarea = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    function select(event: Event) {
      const detail: unknown = (event as CustomEvent<unknown>).detail;
      if (typeof detail !== 'string' || submitting) return;
      setInput(detail.replaceAll('{scope}', terminalSymbol(thread.scope))); setPreview(null); setComposerError(null);
      textarea.current?.focus();
    }
    window.addEventListener('terminal-command-selected', select);
    return () => window.removeEventListener('terminal-command-selected', select);
  }, [thread.scope, submitting]);

  async function submit(event?: FormEvent) {
    event?.preventDefault();
    const next = toCommandPreview(input, thread.scope, thread.kind);
    if (!next.command) return;
    if (preview) {
      const enteredAt = performance.now();
      setSubmitting(true);
      setComposerError(null);
      try {
        await onEntry(input.trim(), preview, enteredAt);
        setInput('');
        setPreview(null);
        textarea.current?.focus();
      } catch (entryError) {
        setComposerError(errorMessage(entryError));
      } finally {
        setSubmitting(false);
      }
    } else {
      setSubmitting(true);
      setComposerError(null);
      try {
        const parsed = next.mode === 'command' && isDesktopRuntime()
          ? await parseTerminalCommand(next.command)
          : null;
        setPreview({
          ...next,
          command: parsed?.canonicalText ?? next.command,
        });
      } catch (parseError) {
        setComposerError(errorMessage(parseError));
      } finally {
        setSubmitting(false);
      }
    }
  }

  function onKeyDown(event: ReactKeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      void submit();
    }
  }

  useEffect(() => {
    setPreview(null);
    setComposerError(null);
  }, [input]);

  return (
    <div className="composer-wrap">
      {preview && (
        <div className="command-preview">
          <span>
            {preview.mode === 'view' ? <Sparkles /> : <Command />}
            {preview.mode === 'view'
              ? 'Review view request'
              : preview.translated
                ? 'Review translated command'
                : 'Command ready'}
          </span>
          <code>{preview.command}</code>
          <small>
            {preview.mode === 'view'
              ? 'The request will be matched only to verified read-only blocks. Press Enter again to build it.'
              : preview.translated
              ? 'Natural language never executes invisibly. Press Enter again to add this command to the thread.'
              : 'Press Enter again to add this command to the thread.'}
          </small>
        </div>
      )}
      {composerError && <div className="composer-error" role="alert">{composerError}</div>}
      <form className="composer" onSubmit={(event) => void submit(event)}>
        <div className="composer-scope">
          <Boxes />
          <span>{thread.scope}</span>
          <ChevronDown />
        </div>
        <textarea
          ref={textarea}
          rows={1}
          value={input}
          onChange={(event) => setInput(event.target.value)}
          onKeyDown={onKeyDown}
          placeholder="Ask about this scope or enter a command…"
          aria-label="Thread composer"
        />
        <button className="composer-send" type="submit" disabled={!input.trim() || submitting} aria-label="Preview command">
          {preview ? <ArrowRight /> : <Send />}
        </button>
        <div className="composer-hint">
          <span><kbd>Enter</kbd> preview</span>
          <span><kbd>⇧ Enter</kbd> new line</span>
        </div>
      </form>
    </div>
  );
}
