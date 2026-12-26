let activeHandlers: Record<string, (args: unknown) => unknown> = {};

export function setTauriMockHandlers(handlers: Record<string, (args: unknown) => unknown>) {
  activeHandlers = handlers;
}

export function installTauriMock(handlers: Record<string, (args: unknown) => unknown>) {
  setTauriMockHandlers(handlers);
  let next = 1;
  const target = window as typeof window & Record<string, unknown>;
  target.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
  target.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    transformCallback: (callback: unknown) => { const id = next++; target[`_${id}`] = callback; return id; },
    unregisterCallback: () => undefined,
    convertFileSrc: (path: string) => path,
    invoke: async (command: string, args?: unknown) => command === 'plugin:event|listen' ? next++ : activeHandlers[command]?.(args ?? {}) ?? null,
  };
}
