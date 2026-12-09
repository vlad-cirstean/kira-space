import type { PaletteColor } from '@shared/domain/color';
import type {
  ApiEnvironment,
  ApiVariable,
  ApiVariableHistoryEntry,
} from '@shared/domain/variables';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
import { queryClient } from '@workbench/state/queryClient';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { defineStore } from 'pinia';
import { computed, reactive, ref, toRefs, watch } from 'vue';
import { control } from '../../bridge/control';
import { useTabIncognitoStore } from '../../state/tabIncognito';
import { runReveal } from '../reveal';
import { openVariablesTab } from '../tabs';
import {
  apiEnvironmentsKey,
  apiEnvironmentsQueryOptions,
  loadCollectionsTree,
  loadEnvironments,
  loadVariableRows,
  reconcileEnvironments,
  refreshApiQuery,
} from './apiQueries';
import { useCollectionsStore } from './collections';
import { createRevealExpiry } from './revealExpiry';

// Environment list and the app-global active selection, re-listed after every mutation (not
// patched): the list is small. Independent of `useVariableSetStore`.

export const useVariablesStore = defineStore('variables', () => {
  // An environment CRUD failure message, cleared on the next success. `queryClient` is explicit:
  // unit tests build this store without an app.
  const surface = useTaskAction({ queryClient });

  function dismissError(): void {
    surface.reset();
  }

  // The list is TanStack Query's cache; this observer lives app-long so `invalidateQueries` always
  // has one. `queryClient` is explicit: main.ts creates stores before the plugin.
  const envQuery = useQuery(apiEnvironmentsQueryOptions(), queryClient);

  const environments = computed<ApiEnvironment[]>(() => envQuery.data.value ?? []);
  const loaded = computed(() => envQuery.data.value !== undefined);

  const activeEnvironment = computed<ApiEnvironment | null>(
    () => environments.value.find((e) => e.isActive) ?? null,
  );

  /**
   * '' when none is active, like SetActiveEnvironment's id arg and what `control.httpSend`'s
   * environmentId carries.
   */
  const activeEnvironmentId = computed(() => activeEnvironment.value?.id ?? '');

  /**
   * Active environment's colour for the toolbar rail and head dot; 'none' when none. Always
   * defined, so ViewChrome's `envColor` drives the dot, not a connection colour.
   */
  const activeEnvironmentColor = computed<PaletteColor>(
    () => activeEnvironment.value?.color ?? 'none',
  );

  /**
   * Every list mutation refreshes this key then reconciles: `reconcileEnvironments` evicts cached
   * variables queries whose owner is gone.
   */
  async function afterEnvironmentsListChange(): Promise<void> {
    await refreshApiQuery(apiEnvironmentsKey);
    reconcileEnvironments();
  }

  const setActiveEnvironmentMutation = useMutation(
    {
      mutationKey: ['apiEnvironments', 'setActive'],
      mutationFn: (id: string) => control.variablesSetActiveEnvironment(id),
      onSuccess: afterEnvironmentsListChange,
    },
    queryClient,
  );

  async function setActiveEnvironment(id: string): Promise<boolean> {
    return surface.run(() => setActiveEnvironmentMutation.mutateAsync(id));
  }

  // ---- The per-tab environment override ---- An incognito tab's pick lives in memory, never
  // `api_environments.is_active`; until picked it inherits the app-wide selection.
  const incognitoEnvByTab = new Map<string, string>(); // tabId to environment id

  function environmentIdForTab(tabId: string): string {
    if (useTabIncognitoStore().isIncognito(tabId) && incognitoEnvByTab.has(tabId)) {
      return incognitoEnvByTab.get(tabId) as string;
    }
    return activeEnvironmentId.value;
  }

  function environmentColorForTab(tabId: string): PaletteColor {
    if (!useTabIncognitoStore().isIncognito(tabId) || !incognitoEnvByTab.has(tabId))
      return activeEnvironmentColor.value;
    const id = incognitoEnvByTab.get(tabId);
    return environments.value.find((e) => e.id === id)?.color ?? 'none';
  }

  /** In-memory when the tab is incognito, else the app-wide write (setActiveEnvironment). */
  async function selectEnvironmentForTab(tabId: string, id: string): Promise<void> {
    if (useTabIncognitoStore().isIncognito(tabId)) {
      incognitoEnvByTab.set(tabId, id);
      return;
    }
    await setActiveEnvironment(id);
  }

  registerTabRuntimeCleanup((tabId) => {
    incognitoEnvByTab.delete(tabId);
  });

  // Nothing else clears an incognito override: after its environment is deleted (even in another
  // window) it kept substituting the old plain values while Go resolved no secrets. Skipped while
  // the list is unloaded, so it never wipes overrides.
  watch(environments, (list) => {
    if (envQuery.data.value === undefined) return;
    const ids = new Set(list.map((e) => e.id));
    for (const [tabId, envId] of incognitoEnvByTab) {
      if (!ids.has(envId)) incognitoEnvByTab.delete(tabId);
    }
  });

  const createEnvironmentMutation = useMutation(
    {
      mutationKey: ['apiEnvironments', 'create'],
      mutationFn: (args: { name: string; description: string; color: PaletteColor }) =>
        control.variablesCreateEnvironment(args.name, args.description, args.color),
      onSuccess: afterEnvironmentsListChange,
    },
    queryClient,
  );

  async function createEnvironment(
    name: string,
    description = '',
    color: PaletteColor = 'none',
  ): Promise<ApiEnvironment | undefined> {
    let env: ApiEnvironment | undefined;
    await surface.run(async () => {
      env = await createEnvironmentMutation.mutateAsync({ name, description, color });
    });
    return env;
  }

  const reorderEnvironmentsMutation = useMutation(
    {
      mutationKey: ['apiEnvironments', 'reorder'],
      mutationFn: (ids: string[]) => control.variablesReorderEnvironments(ids),
      onSuccess: afterEnvironmentsListChange,
    },
    queryClient,
  );

  async function reorderEnvironments(ids: readonly string[]): Promise<boolean> {
    return surface.run(() => reorderEnvironmentsMutation.mutateAsync([...ids]));
  }

  const deleteEnvironmentMutation = useMutation(
    {
      mutationKey: ['apiEnvironments', 'delete'],
      mutationFn: (id: string) => control.variablesDeleteEnvironment(id),
      onSuccess: afterEnvironmentsListChange,
    },
    queryClient,
  );

  /**
   * Removes the environment's file. Deleting the active one leaves none active; its open column
   * leaves the Variables tab with the next list.
   */
  async function deleteEnvironment(id: string): Promise<void> {
    await surface.run(async () => {
      await deleteEnvironmentMutation.mutateAsync(id);
    });
  }

  const duplicateEnvironmentMutation = useMutation(
    {
      mutationKey: ['apiEnvironments', 'duplicate'],
      mutationFn: (id: string) => control.variablesDuplicateEnvironment(id),
      onSuccess: afterEnvironmentsListChange,
    },
    queryClient,
  );

  /** The copy is never active. */
  async function duplicateEnvironment(id: string): Promise<ApiEnvironment | undefined> {
    let env: ApiEnvironment | undefined;
    await surface.run(async () => {
      env = await duplicateEnvironmentMutation.mutateAsync(id);
    });
    return env;
  }

  // ---- the environments surface ---- `openEnvironments()` is the one entry point (opens or
  // focuses the tab); the observer is live, so no refresh.
  function openEnvironments(collectionId?: string): void {
    openVariablesTab(collectionId);
  }

  return {
    error: surface.error,
    environments,
    loaded,
    activeEnvironment,
    activeEnvironmentId,
    activeEnvironmentColor,
    dismissError,
    setActiveEnvironment,
    environmentIdForTab,
    environmentColorForTab,
    selectEnvironmentForTab,
    createEnvironment,
    reorderEnvironments,
    deleteEnvironment,
    duplicateEnvironment,
    openEnvironments,
  };
});

// ---- the gated reveal and the history popover ---- What a query cache cannot hold: reveal/history
// failure messages, the gated reveal and the popover. They reach each other, so one store.

interface HistoryMenuState {
  open: boolean;
  variableId: string | null;
  entries: ApiVariableHistoryEntry[];
}

// ---- the merged value/secret cache, shared by both protocols ---- Pure functions over rows, not
// store members.

/**
 * A duplicate name within one scope resolves first-wins by sort_order: rows arrive in that order,
 * so later same-named rows are skipped.
 */
function firstWinsByName(rows: ApiVariable[]): Map<string, { value: string; isSecret: boolean }> {
  const out = new Map<string, { value: string; isSecret: boolean }>();
  for (const v of rows) {
    if (!out.has(v.name)) out.set(v.name, { value: v.value, isSecret: v.isSecret });
  }
  return out;
}

/** Environment over collection. */
export function mergeVariableRows(
  collectionRows: ApiVariable[],
  environmentRows: ApiVariable[],
): { values: Record<string, string>; secretNames: string[] } {
  const merged = firstWinsByName(collectionRows);
  for (const [name, entry] of firstWinsByName(environmentRows)) {
    merged.set(name, entry); // environment wins over collection
  }
  const values: Record<string, string> = {};
  const secretNames: string[] = [];
  for (const [name, entry] of merged) {
    if (entry.isSecret) secretNames.push(name);
    else values[name] = entry.value;
  }
  return { values, secretNames };
}

/** variablesForSend's own ids-only half. */
async function apiIdsForTab(
  tabId: string,
  itemId: string | null,
): Promise<{ collectionId: string; environmentId: string }> {
  // Awaits the tree and environments queries first (cache-first), closing the "tree not loaded yet"
  // gap at send time.
  const [, environments] = await Promise.all([loadCollectionsTree(), loadEnvironments()]);
  const collections = useCollectionsStore();
  const collectionId = collections.collectionIdFor({ itemId });
  const tabEnvironmentId = useVariablesStore().environmentIdForTab(tabId);
  // The collection's binding picks the environment: off reads none, active follows the tab, a
  // stem pins one. A scratch request has no collection and follows the tab.
  const binding = collections.collectionRecord(collectionId)?.environment ?? 'active';
  if (binding === 'active') return { collectionId, environmentId: tabEnvironmentId };
  if (binding === 'off') return { collectionId, environmentId: '' };
  const pinned = environments.find((e) => e.file === `${binding}.environment.yaml`);
  return { collectionId, environmentId: pinned?.id ?? '' };
}

/**
 * Shared by both request states and views via variableCompletion.ts. Awaiting `loadVariableRows`
 * means a send after an invalidation refetches first, so stale plain values never substitute.
 */
export async function variablesForSend(
  tabId: string,
  itemId: string | null,
): Promise<{
  collectionId: string;
  environmentId: string;
  values: Record<string, string>;
  secretNames: string[];
}> {
  const { collectionId, environmentId } = await apiIdsForTab(tabId, itemId);
  const [collectionRows, environmentRows] = await Promise.all([
    loadVariableRows('collection', collectionId),
    loadVariableRows('environment', environmentId),
  ]);
  return { collectionId, environmentId, ...mergeVariableRows(collectionRows, environmentRows) };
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
      (confirmed) => control.variablesReveal(id, confirmed),
      (value) => {
        revealedValues[id] = value;
        revealedValuesExpiry.schedule(id);
      },
      onError,
      t('studio.api.reveal.variable.body'),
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
      const entries = await control.variablesHistory(variableId);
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
      (confirmed) => control.variablesRevealHistory(historyId, confirmed),
      (value) => {
        revealedHistoryValues[historyId] = value;
        revealedHistoryValuesExpiry.schedule(historyId);
      },
      setVariableSetError,
      t('studio.api.reveal.history.body'),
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
