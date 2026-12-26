import {
  useMemo,
  useState,
  useSyncExternalStore,
  type SetStateAction,
} from 'react';
import type { PastedGrid } from '@/lib/paste';

interface Draft {
  input: string;
  attachments: File[];
  pickedCompanies: { id: string; name: string }[];
  deepResearch: boolean;
  pastedGrid: PastedGrid | null;
  pasteMode: boolean;
  pasteAction: 'check' | 'use';
  submitting: boolean;
  composerError: string | null;
}

const blank: Draft = {
  input: '',
  attachments: [],
  pickedCompanies: [],
  deepResearch: false,
  pastedGrid: null,
  pasteMode: false,
  pasteAction: 'check',
  submitting: false,
  composerError: null,
};

// The thread workspace owns this store, outside the per-thread evidence and
// citation scopes. Only its active composer subscribes. File references and
// pasted data never enter persisted settings or cross a workspace boundary.
export function createThreadDrafts() {
  const drafts = new Map<string, Draft>();
  const listeners = new Set<() => void>();
  const read = (id: string) => drafts.get(id) ?? blank;
  return {
    read,
    write(id: string, change: (current: Draft) => Draft) {
      const current = read(id);
      const next = change(current);
      if (current === next) return;
      if (
        !next.input &&
        !next.attachments.length &&
        !next.pastedGrid &&
        !next.deepResearch &&
        !next.composerError &&
        !next.submitting &&
        !next.pasteMode &&
        !next.pickedCompanies.length
      )
        drafts.delete(id);
      else drafts.set(id, next);
      for (const update of listeners) update();
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export function useThreadDraft(
  threadId: string,
  workspaceDrafts?: ReturnType<typeof createThreadDrafts>,
) {
  const [local] = useState(createThreadDrafts);
  const store = workspaceDrafts ?? local;
  const draft = useSyncExternalStore(
    store.subscribe,
    () => store.read(threadId),
    () => blank,
  );
  const setters = useMemo(() => {
    function field<K extends keyof Draft>(key: K) {
      return (value: SetStateAction<Draft[K]>) => {
        store.write(threadId, previous => {
          const next =
            typeof value === 'function' ? value(previous[key]) : value;
          return Object.is(next, previous[key])
            ? previous
            : { ...previous, [key]: next };
        });
      };
    }
    return {
      setInput: field('input'),
      setAttachments: field('attachments'),
      setPickedCompanies: field('pickedCompanies'),
      setDeepResearch: field('deepResearch'),
      setPastedGrid: field('pastedGrid'),
      setPasteMode: field('pasteMode'),
      setPasteAction: field('pasteAction'),
      setSubmitting: field('submitting'),
      setComposerError: field('composerError'),
      sent: (submitted: Draft) => {
        // Completion can arrive after a switch or while another draft is being typed.
        store.write(threadId, current => {
          const input = current.input === submitted.input ? '' : current.input;
          const sameGrid = current.pastedGrid === submitted.pastedGrid;
          return {
            ...current,
            input,
            pickedCompanies: input ? current.pickedCompanies : [],
            attachments: current.attachments.filter(
              file => !submitted.attachments.includes(file),
            ),
            pastedGrid: sameGrid ? null : current.pastedGrid,
            pasteMode: sameGrid ? false : current.pasteMode,
            pasteAction: sameGrid ? 'check' : current.pasteAction,
            submitting: false,
          };
        });
      },
    };
  }, [store, threadId]);
  return { draft, ...setters };
}
