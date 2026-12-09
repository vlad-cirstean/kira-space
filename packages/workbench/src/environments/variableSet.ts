import type { ApiVariableHistoryEntry } from '@shared/domain/variables';
import { t } from '@theme/i18n';
import { defineStore } from 'pinia';
import { reactive, ref, toRefs } from 'vue';
import { errorText } from '../bridge/codedError';
import { registerTabRuntimeCleanup } from '../state/tabRuntime';
import { useEnvironmentsModule } from './module';
import { runReveal } from './reveal';
import { createRevealExpiry } from './revealExpiry';

// The gated reveal and the history popover: what a query cache cannot hold (failure messages,
// transient plaintext). They reach each other, so one store.

interface HistoryMenuState {
  open: boolean;
  variableId: string | null;
  entries: ApiVariableHistoryEntry[];
}

export const useVariableSetStore = defineStore('variableSet', () => {
  const error = ref<string | null>(null);

  registerTabRuntimeCleanup(() => {
    // A stale reveal left by one tab must never let a later-opened tab (or Copy as curl dialog)
    // skip its own re-auth gate.
    clearRevealed();
  });

  function setVariableSetError(message: string | null): void {
    error.value = message;
  }

  // ---- the gated reveal ----

  /**
   * A revealed variable's plaintext by id: transient, cleared on dialog close, never written to tab
   * state or a collection row; the only place a secret's plaintext exists in the renderer. Shared
   * with curl.ts's reveal loop, so every dialog that populates it must call `clearRevealed`.
   */
  const revealedValues = reactive<Record<string, string>>({});

  const revealedValuesExpiry = createRevealExpiry(revealedValues);

  /**
   * Drops every revealed secret's plaintext, from every close path that can populate
   * `revealedValues`. Dropped, not scrubbed (JS cannot zero a string); also cancels the
   * grace-expiry timer so a late callback cannot hit a repopulated map.
   */
  function clearRevealed(): void {
    revealedValuesExpiry.clearAll();
  }

  function forgetRevealed(id: string): void {
    revealedValuesExpiry.drop(id);
  }

  /**
   * Runs over http/reveal.ts's shared recurse-once switch, also used by `revealHistoryEntry`.
   * `onError` is required: no singleton dialog error field exists.
   */
  async function revealVariable(
    id: string,
    onError: (message: string) => void,
  ): Promise<string | undefined> {
    return runReveal(
      (confirmed) => useEnvironmentsModule().reveal(id, confirmed),
      (value) => {
        revealedValues[id] = value;
        revealedValuesExpiry.schedule(id);
      },
      onError,
      t('workbench.environments.reveal.variable.body'),
    );
  }

  // ---- the per-variable history popover ----

  const historyMenuState = reactive<HistoryMenuState>({
    open: false,
    variableId: null,
    entries: [],
  });

  /**
   * A revealed history entry's plaintext by entry id, transient like `revealedValues`, cleared when
   * the popover closes.
   */
  const revealedHistoryValues = reactive<Record<string, string>>({});

  // Re-mask a revealed prior value when its grace expires: a popover left open would otherwise hold
  // a decrypted history value indefinitely.
  const revealedHistoryValuesExpiry = createRevealExpiry(revealedHistoryValues);

  function clearRevealedHistory(): void {
    revealedHistoryValuesExpiry.clearAll();
  }

  /**
   * VariablesMatrix.vue's popover unmounts without `@close` when moving between cells; clearing
   * here first closes that gap. Guarded: the write commits only if `variableId` did not change
   * during the `variablesHistory` await.
   */
  async function openHistoryMenu(variableId: string): Promise<void> {
    clearRevealedHistory();
    historyMenuState.variableId = variableId;
    historyMenuState.open = true;
    try {
      const entries = await useEnvironmentsModule().history(variableId);
      if (historyMenuState.variableId === variableId) {
        historyMenuState.entries = entries;
      }
    } catch (err) {
      if (historyMenuState.variableId === variableId) {
        setVariableSetError(errorText(err));
      }
    }
  }

  function closeHistoryMenu(): void {
    historyMenuState.open = false;
    historyMenuState.variableId = null;
    historyMenuState.entries = [];
    clearRevealedHistory();
  }

  /** `runReveal` over `api_variable_history` instead of `api_variables`. */
  async function revealHistoryEntry(historyId: string): Promise<string | undefined> {
    return runReveal(
      (confirmed) => useEnvironmentsModule().revealHistory(historyId, confirmed),
      (value) => {
        revealedHistoryValues[historyId] = value;
        revealedHistoryValuesExpiry.schedule(historyId);
      },
      setVariableSetError,
      t('workbench.environments.reveal.history.body'),
    );
  }

  return {
    error,
    revealedValues,
    revealedHistoryValues,
    ...toRefs(historyMenuState),
    setVariableSetError,
    clearRevealed,
    forgetRevealed,
    revealVariable,
    openHistoryMenu,
    closeHistoryMenu,
    revealHistoryEntry,
  };
});
