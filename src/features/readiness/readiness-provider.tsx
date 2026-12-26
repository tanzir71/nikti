import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from 'react';
import type { Readiness } from '@contracts/index';
import { getReadiness, isDesktopRuntime } from '@/lib/ipc';

interface ReadinessState {
  snapshot: Readiness | null;
  error: string | null;
  checking: boolean;
  refresh: () => Promise<void>;
}
const ReadinessContext = createContext<ReadinessState>({
  snapshot: null,
  error: null,
  checking: false,
  refresh: async () => undefined,
});
export const useReadiness = () => useContext(ReadinessContext);

export function ReadinessProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<Omit<ReadinessState, 'refresh'>>({ snapshot: null, error: null, checking: true });
  const active = useRef(true);
  const revision = useRef(0);
  const refresh = useCallback(async () => {
    if (!isDesktopRuntime()) {
      if (active.current) setState({ snapshot: null, error: 'Open the desktop application to use local databases, imports, and source connections.', checking: false });
      return;
    }
    const current = ++revision.current;
    setState((value) => ({ ...value, checking: true }));
    try {
      const snapshot = await getReadiness();
      if (active.current && current === revision.current) setState({ snapshot, error: null, checking: false });
    } catch (error) {
      if (active.current && current === revision.current) setState((value) => ({ ...value, error: String(error), checking: false }));
    }
  }, []);

  useEffect(() => {
    active.current = true;
    void refresh();
    const onChanged = () => void refresh();
    window.addEventListener('workbench-data-changed', onChanged);
    return () => {
      active.current = false;
      window.removeEventListener('workbench-data-changed', onChanged);
    };
  }, [refresh]);
  return <ReadinessContext.Provider value={{ ...state, refresh }}>{children}</ReadinessContext.Provider>;
}
