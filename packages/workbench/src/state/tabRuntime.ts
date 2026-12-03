// Leaf cleanup registry that breaks the cycle between state/tabs.ts and each view kind's state
// module. A kind never loaded registers nothing, since it created no per-tab record.
const cleanups = new Set<(tabId: string) => void>();

export function registerTabRuntimeCleanup(fn: (tabId: string) => void): void {
  cleanups.add(fn);
}

export function cleanupTabRuntime(tabId: string): void {
  for (const fn of cleanups) fn(tabId);
}
