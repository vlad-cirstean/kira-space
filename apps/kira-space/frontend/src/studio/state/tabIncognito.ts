import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { reactive } from 'vue';

// Per-tab in-memory flag suppressing every persistence write a request tab reaches. Own module:
// avoids a tabs.ts import cycle. New writes must consult isIncognito.
export const useTabIncognitoStore = defineStore('tabIncognito', () => {
  const state = reactive({ ids: new Set<string>() });

  function isIncognito(tabId: string): boolean {
    return state.ids.has(tabId);
  }

  // Turning incognito on flushes the tab's row at once; tabs.ts registers a listener below (a
  // direct call would recreate the cycle).
  const onSetListeners = new Set<(tabId: string, on: boolean) => void>();

  function registerIncognitoSetListener(fn: (tabId: string, on: boolean) => void): void {
    onSetListeners.add(fn);
  }

  function setIncognito(tabId: string, on: boolean): void {
    if (on) state.ids.add(tabId);
    else state.ids.delete(tabId);
    for (const fn of onSetListeners) fn(tabId, on);
  }

  // Closing a tab drops its flag through the same cleanup as other per-tab runtimes.
  registerTabRuntimeCleanup((tabId) => {
    state.ids.delete(tabId);
  });

  return { isIncognito, registerIncognitoSetListener, setIncognito };
});
