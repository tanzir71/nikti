import { desktop as invoke } from '@/lib/ipc';
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from 'react';
import type { OpenDocument } from '@/modules/library/reader-target';
import type { ThreadMessage } from '@contracts/index';
import { isDesktopRuntime } from '@/lib/ipc';

export interface FileDetails {
  name: string | null;
  hash: string;
  fetchedAt: number | null;
  attached: boolean;
  pages: number | null;
  public: boolean;
  origin?: string | null;
}

interface Materials {
  files: Record<string, FileDetails>;
  questions: string[];
  calls?: Array<{
    id: string;
    title: string;
    ended: number;
    audio: boolean;
    answers: number;
    turns: number;
  }>;
}

const Context = createContext<
  Materials & {
    error?: string;
    add?: (question: string) => Promise<void>;
    reading?: boolean;
    searchFilings?: () => void;
    openCall?: (id: string) => void;
    openDocument?: OpenDocument;
  }
>({ files: {}, questions: [] });

export function MaterialScope({
  threadId,
  messages,
  responding,
  children,
  searchFilings,
  openCall,
  openDocument,
}: {
  threadId: string;
  messages: ThreadMessage[];
  responding: boolean;
  children: ReactNode;
  searchFilings?: () => void;
  openCall?: (id: string) => void;
  openDocument?: OpenDocument;
}) {
  const [materials, setMaterials] = useState<Materials>({
    files: {},
    questions: [],
  });
  const [error, setError] = useState<string>();
  const [revision, setRevision] = useState(0);
  const add = useCallback(
    async (question: string) => {
      await invoke('add_call_question', { threadId, question });
      setRevision(current => current + 1);
    },
    [threadId],
  );
  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let active = true;
    const publicIds = new Set<string>();
    for (const message of messages) {
      for (const card of message.grounding?.cards ?? []) {
        if (card.citation && card.sourceKind === 'public_dataset')
          publicIds.add(card.citation.documentId);
      }
    }
    void invoke<Materials>('thread_materials', {
      threadId,
      publicIds: [...publicIds],
    })
      .then(result => {
        if (active) {
          setMaterials(result ?? { files: {}, questions: [] });
          setError(undefined);
        }
      })
      .catch((reason: unknown) => {
        if (active) setError(String(reason));
      });
    return () => {
      active = false;
    };
  }, [threadId, revision, messages, responding]);
  return (
    <Context.Provider
      value={{
        ...materials,
        add,
        error,
        searchFilings,
        openCall,
        openDocument,
        reading: responding,
      }}
    >
      {children}
    </Context.Provider>
  );
}

export function useMaterials() {
  return useContext(Context);
}
