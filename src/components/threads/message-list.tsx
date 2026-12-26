import { PRODUCT_NAME } from '@/brand';
import { Check, CircleAlert, CircleDashed, Copy, RotateCcw } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { ArtifactSummary, FetchReport, ThreadMessage } from '@contracts/index';

import { MarkdownMessage } from '@/components/markdown/markdown-message';
import { AssistantMessage } from '@/components/threads/assistant-message';
import { evidenceClipboardText } from '@/components/threads/evidence-data';
import { CarriedContextLine } from './message-context';

interface MessageListProps {
  messages: ThreadMessage[];
  artifacts: ArtifactSummary[];
  fetchReports?: Record<string, FetchReport>;
  responding: boolean;
  progressDetail: string | null;
  streamingContent?: string;
  warnings: Record<string, string>;
  onRetry: (message: ThreadMessage) => void;
  onEvidence: (cardId: string) => void;
  onArtifact: (artifactId: string) => void;
  onArtifactsChanged: () => void;
}

export function MessageList({ messages, artifacts, fetchReports = {}, responding, progressDetail, streamingContent = '', warnings, onRetry, onEvidence, onArtifact, onArtifactsChanged }: MessageListProps) {
  const list = useRef<HTMLElement>(null);
  const [copiedMessageId, setCopiedMessageId] = useState<string | null>(null);
  const [nextStepsBelow, setNextStepsBelow] = useState(false);
  const liveChartIds = useMemo(() => new Set(
    messages.flatMap((message) => message.grounding?.charts ?? []).slice(-25).map((chart) => chart.id),
  ), [messages]);
  const latestAssistantId = useMemo(
    () => [...messages].reverse().find((message) => message.role === 'assistant')?.id ?? null,
    [messages],
  );

  useEffect(() => {
    if (!latestAssistantId) return;
    list.current
      ?.querySelector<HTMLElement>(`[data-message-id="${latestAssistantId}"]`)
      ?.scrollIntoView?.({ behavior: 'smooth', block: 'start' });
  }, [latestAssistantId]);

  useEffect(() => {
    const root = list.current;
    if (!root || !latestAssistantId) {
      setNextStepsBelow(false);
      return;
    }
    const scroller = root.closest<HTMLElement>('.artifact-stack');
    const measure = () => {
      const bar = root.querySelector<HTMLElement>(`[data-message-id="${latestAssistantId}"] .follow-up-bar:not(.collapsed)`);
      if (!bar) {
        setNextStepsBelow(false);
        return;
      }
      const viewportBottom = scroller?.getBoundingClientRect().bottom ?? window.innerHeight;
      setNextStepsBelow(bar.getBoundingClientRect().top > viewportBottom - 8);
    };
    const frame = window.requestAnimationFrame(measure);
    const target: HTMLElement | Window = scroller ?? window;
    target.addEventListener('scroll', measure, { passive: true });
    window.addEventListener('resize', measure);
    return () => {
      window.cancelAnimationFrame(frame);
      target.removeEventListener('scroll', measure);
      window.removeEventListener('resize', measure);
    };
  }, [latestAssistantId, messages.length, responding]);

  function showNextSteps() {
    if (!latestAssistantId) return;
    list.current
      ?.querySelector<HTMLElement>(`[data-message-id="${latestAssistantId}"] .follow-up-bar:not(.collapsed)`)
      ?.scrollIntoView?.({ behavior: 'smooth', block: 'end' });
  }

  async function copyMessage(message: ThreadMessage) {
    await navigator.clipboard.writeText(message.grounding?.cards.length && !message.grounding.claims.length ? evidenceClipboardText(message.grounding.cards) : message.content);
    setCopiedMessageId(message.id);
    window.setTimeout(() => setCopiedMessageId((current) => current === message.id ? null : current), 1_500);
  }

  return (
    <section ref={list} className="conversation-messages" aria-label="Conversation" aria-live="polite">
      {messages.map((message) => (
        <article className={`conversation-message ${message.role}`} key={message.id} data-message-id={message.id}>
          <header>
            <span><strong>{message.role === 'user' ? 'You' : PRODUCT_NAME}</strong>{message.viaFollowUp && <small className="suggested-message-mark">suggested</small>}<time dateTime={message.createdAt}>{new Date(message.createdAt).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })}</time></span>
            <button type="button" aria-label="Copy message" title="Copy message" onClick={() => void copyMessage(message)}>{copiedMessageId === message.id ? <Check /> : <Copy />}</button>
          </header>
          {message.role === 'assistant' ? (
            <AssistantMessage
              message={message}
              fetchReport={fetchReports[message.id]}
              artifacts={artifacts.filter((artifact) => artifact.messageId === message.id)}
              onEvidence={onEvidence}
              onArtifact={onArtifact}
              liveChartIds={liveChartIds}
              onArtifactsChanged={onArtifactsChanged}
              latest={message.id === latestAssistantId}
            />
          ) : <><p dir="auto">{message.content}</p><CarriedContextLine messageId={message.id} /></>}
          {warnings[message.id] && <small className="conversation-freshness-notice">{warnings[message.id]}</small>}
        </article>
      ))}
      {responding && (
        <article className="conversation-message assistant pending" role="status">
          {streamingContent ? (
            <>
              <header><span><strong>{PRODUCT_NAME}</strong><small>Streaming</small></span></header>
              <MarkdownMessage content={streamingContent} streaming />
            </>
          ) : (
            <div className="conversation-processing"><CircleDashed /><span>{progressDetail ?? 'Working on your response...'}</span></div>
          )}
        </article>
      )}
      {!responding && messages.at(-1)?.role === 'user' && (
        <article className="conversation-message assistant failed" role="alert"><div className="conversation-processing"><CircleAlert /><span>The response did not complete.</span><button type="button" className="conversation-retry-button" onClick={() => onRetry(messages[messages.length - 1])}><RotateCcw /> Retry response</button></div></article>
      )}
      {nextStepsBelow && <button className="next-steps-jump" type="button" onClick={showNextSteps}>Next steps ↓</button>}
    </section>
  );
}
