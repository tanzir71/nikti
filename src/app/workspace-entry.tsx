import { useEffect, useState, type ReactNode } from 'react';
import type { WorkspaceState } from '@contracts/index';
import { OnboardingDialog } from '@/features/onboarding/onboarding-dialog';
import { errorMessage } from '@/lib/error-message';
import {
  desktop,
  getWorkspaceState,
  isDesktopRuntime,
  switchWorkspace,
} from '@/lib/ipc';
import { SETUP_VERSION, useUiStore } from '@/store/ui-store';
import { BrandWordmark, Button } from '@/ui';

type Entry =
  | { kind: 'opening' }
  | { kind: 'failed'; message: string }
  | { kind: 'setup' | 'ready'; workspace: WorkspaceState };

type Props = {
  children: (
    workspace: WorkspaceState,
    enter: (next: WorkspaceState) => void,
  ) => ReactNode;
};

const preview: WorkspaceState = { id: 'primary', sampleAvailable: true };

// Mount the Desk and its subscriptions only after choosing the correct workspace.
// The webview preference can outlive a workspace, so it cannot authorize entry.
export function WorkspaceEntry({ children }: Props) {
  const [request, setRequest] = useState<{ workspace?: WorkspaceState }>({});
  const [entry, setEntry] = useState<Entry>({ kind: 'opening' });

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let live = true;
    async function open() {
      try {
        const workspace = request.workspace ?? (await getWorkspaceState());
        if (!live) return;
        if (workspace.id === 'primary') {
          const started = await desktop<boolean>('setup_started');
          if (!live) return;
          if (!started) {
            setEntry({ kind: 'setup', workspace });
            return;
          }
          const store = useUiStore.getState();
          if (store.onboardingVersion < SETUP_VERSION)
            store.completeOnboarding();
        }
        setEntry({ kind: 'ready', workspace });
      } catch (error) {
        if (live) setEntry({ kind: 'failed', message: errorMessage(error) });
      }
    }
    void open();
    return () => {
      live = false;
    };
  }, [request]);

  function enter(workspace?: WorkspaceState) {
    const store = useUiStore.getState();
    store.setSelectedThreadId(null);
    store.setPaletteOpen(false);
    setEntry({ kind: 'opening' });
    setRequest({ workspace });
  }

  if (!isDesktopRuntime()) return children(preview, enter);
  if (entry.kind === 'ready') return children(entry.workspace, enter);
  if (entry.kind === 'setup') {
    return (
      <OnboardingDialog
        onDone={async sample => {
          enter(sample ? await switchWorkspace('sample') : entry.workspace);
        }}
      />
    );
  }
  return (
    <main className="workspace-opening">
      <BrandWordmark />
      {entry.kind === 'failed' ? (
        <>
          <p role="alert">{entry.message}</p>
          <Button onClick={() => enter()}>Try again</Button>
        </>
      ) : (
        <p role="status">Opening workspace…</p>
      )}
    </main>
  );
}
