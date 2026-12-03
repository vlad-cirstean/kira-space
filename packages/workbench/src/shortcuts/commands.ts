// Per-id registry the active view fills on mount and clears on unmount. Only one view is mounted at
// a time (MainView's `v-else-if`), so no active-tab-kind branching is needed.
const handlers = new Map<string, () => void>();

export function registerCommand(id: string, handler: () => void): () => void {
  handlers.set(id, handler);
  return () => {
    if (handlers.get(id) === handler) handlers.delete(id);
  };
}

// No-op, not an error, when nothing registered for `id` (e.g. Find on a definition tab): same as
// every other "nothing to do here" affordance.
export function runCommand(id: string): void {
  handlers.get(id)?.();
}
