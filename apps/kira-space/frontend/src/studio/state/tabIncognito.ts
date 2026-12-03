import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';

// A per-tab in-memory flag that suppresses every persistence write a request tab can reach: one flag checked at each write site, not a parallel non-persisted store ("suppress, don't mirror"). In-memory only, like tabsState.hydrated (state/tabs.ts): no schema change, and a restored session has nothing to restore (an incognito tab was never saved).
// Its own module, not a tabsState field: state/tabKinds.ts reads it for the tab menu and state/tabs.ts imports tabKinds.ts, so the flag in tabs.ts would be a cycle; this module imports only tabRuntime.ts. Any new bridge write reachable from a request tab must consult isIncognito first.
export const useTabIncognitoStore = defineStore('tabIncognito', () => {
  const state = reactive({ ids: new Set<string>() });

  function isIncognito(tabId: string): boolean {
    return state.ids.has(tabId);
  }

  // Turning incognito on must flush the tab's row immediately, not at the next unrelated save; state/tabs.ts registers a listener below (not a direct call, which would recreate the cycle above).
  const onSetListeners = new Set<(tabId: string, on: boolean) => void>();

  function registerIncognitoSetListener(fn: (tabId: string, on: boolean) => void): void {
    onSetListeners.add(fn);
  }

  function setIncognito(tabId: string, on: boolean): void {
    if (on) state.ids.add(tabId);
    else state.ids.delete(tabId);
    for (const fn of onSetListeners) fn(tabId, on);
  }

  // Closing a tab drops its flag through the same cleanup path every other per-tab runtime uses
  // (dropAllPagesForTab, state/tabs.ts).
  registerTabRuntimeCleanup((tabId) => {
    state.ids.delete(tabId);
  });

  return { isIncognito, registerIncognitoSetListener, setIncognito };
});
