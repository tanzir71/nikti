import { useCallback, useEffect, useRef, useState } from 'react';
import { UI_STORAGE_KEY } from '@/brand';
import { useUiStore } from '@/store/ui-store';
import { useTheme } from '@/app/theme';
import { desktop } from '@/lib/ipc';
import { PilotPanel } from './panel';

// This window never mounts the application shell, startup checks, automation
// listeners or another workspace. It starts with an empty, unapproved request.
export function FloatingPilot() {
  useTheme();
  useEffect(() => {
    function reflectTheme(event: StorageEvent) {
      if (event.key === UI_STORAGE_KEY) void useUiStore.persist.rehydrate();
    }
    window.addEventListener('storage', reflectTheme);
    return () => window.removeEventListener('storage', reflectTheme);
  }, []);
  const openingPress = useRef<number | null>(null);
  const [error, setError] = useState('');
  const send = useCallback(
    (
      target: 'close' | 'settings' | 'library' | 'dock' | 'refresh',
      document?: string,
      page?: number,
    ) => {
      void desktop('pilot_return', { target, document, page }).catch(reason =>
        setError(String(reason)),
      );
    },
    [],
  );
  const close = useCallback(() => send('close'), [send]);
  const dock = useCallback(() => send('dock'), [send]);
  return (
    <>
      <PilotPanel
        openingPress={openingPress}
        dock={dock}
        close={close}
        settings={() => send('settings')}
        openDocument={(id, page) => send('library', id, page)}
        refresh={() => send('refresh')}
      />
      {error && (
        <button
          className="pilot-window-error"
          onClick={() => setError('')}
          title="Dismiss"
        >
          <span role="alert">{error}</span>
        </button>
      )}
    </>
  );
}
