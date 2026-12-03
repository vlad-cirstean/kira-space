// Per-id registry the active view fills on mount and clears on unmount; one view is mounted at a
// time (MainView's `v-else-if`).
const handlers = new Map<string, () => void>();

export function registerCommand(id: string, handler: () => void): () => void {
  handlers.set(id, handler);
  return () => {
    if (handlers.get(id) === handler) handlers.delete(id);
  };
}

// No-op when nothing is registered for `id` (e.g. Find on a definition tab), like every other
// "nothing to do here" affordance.
export function runCommand(id: string): void {
  handlers.get(id)?.();
}
