import { useEffect, useState } from 'react';
import type { FetchReceipt, ThreadMessage } from '@contracts/index';
import {
  isDesktopRuntime,
  onConversationFetch,
  onConversationProgress,
  onConversationToken,
} from '@/lib/ipc';
import { errorMessage } from '@/lib/error-message';

interface Pending {
  messageId: string;
  detail: string | null;
  receipts: FetchReceipt[];
}
type Turns = Record<string, Pending>;

// An older retry can finish after the user changes threads. Do not attribute
// its source receipts or draft status to the current question.
export function useTurnActivity(onError: (message: string) => void) {
  const [turns, setTurns] = useState<Turns>({});

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    const stops: Array<() => void> = [];
    const subscribe = (subscription: Promise<() => void>) => {
      void subscription
        .then(stop => {
          if (active) stops.push(stop);
          else stop();
        })
        .catch(error => {
          if (active) onError(errorMessage(error));
        });
    };
    function describe(threadId: string, messageId: string, detail: string) {
      if (!active) return;
      setTurns(current => {
        const turn = current[threadId];
        if (turn?.messageId !== messageId || turn.detail === detail)
          return current;
        return { ...current, [threadId]: { ...turn, detail } };
      });
    }
    subscribe(
      onConversationProgress(({ threadId, messageId, stage, detail }) => {
        describe(
          threadId,
          messageId,
          stage === 'streaming'
            ? detail.startsWith('Receiving structured')
              ? 'Checking the draft against the evidence'
              : 'Drafting a response'
            : detail,
        );
      }),
    );
    // Only the status is public. No model deltas are stored or painted.
    subscribe(
      onConversationToken(({ threadId, messageId }) => {
        describe(threadId, messageId, 'Drafting a response');
      }),
    );
    subscribe(
      onConversationFetch(({ messageId, ordinal, receipt }) => {
        if (!active) return;
        setTurns(current => {
          const entry = Object.entries(current).find(
            ([, turn]) => turn.messageId === messageId,
          );
          if (!entry) return current;
          const [id, turn] = entry;
          const receipts = turn.receipts.slice();
          receipts[ordinal] = receipt;
          return { ...current, [id]: { ...turn, receipts } };
        });
      }),
    );
    return () => {
      active = false;
      stops.forEach(stop => stop());
    };
  }, [onError]);

  function begin(message: ThreadMessage) {
    setTurns(current => ({
      ...current,
      [message.threadId]: { messageId: message.id, detail: null, receipts: [] },
    }));
  }
  function stopping(threadId: string) {
    setTurns(current =>
      current[threadId]
        ? {
            ...current,
            [threadId]: { ...current[threadId], detail: 'Stopping response' },
          }
        : current,
    );
  }
  function finish(message: ThreadMessage) {
    setTurns(current => {
      if (current[message.threadId]?.messageId !== message.id) return current;
      const next = { ...current };
      delete next[message.threadId];
      return next;
    });
  }

  return { turns, begin, stopping, finish };
}
