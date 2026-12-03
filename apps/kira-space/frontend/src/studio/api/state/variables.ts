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

// Environment list and the app-global active selection. Re-listed after every mutation rather than patched
// locally (as http/state/collections.ts): the list is small, so the store cannot drift from what Go stored.
//
// Split from `useVariableSetStore` below (variable-set tab runtime, send-time cache, gated reveal, history
// popover): the two are independent, with no reach in either direction.

export const useVariablesStore = defineStore('variables', () => {
  // An environment CRUD call's own failure message: a failed create/rename/delete/duplicate/
  // reorder/activate leaves the row as it was, so this tells the user why. Cleared on the next
  // successful mutation. queryClient is explicit: unit tests build this store without an app.
  const surface = useTaskAction({ queryClient });

  function dismissError(): void {
    surface.reset();
  }

  // The list is TanStack Query's cache. This observer is app-lifetime (owned by the setup store's effect
  // scope) so `invalidateQueries` always has an active observer. `queryClient` is passed explicitly:
  // main.ts creates stores before `app.use(VueQueryPlugin)`, and unit tests mount no app.
  const envQuery = useQuery(apiEnvironmentsQueryOptions(), queryClient);

  const environments = computed<ApiEnvironment[]>(() => envQuery.data.value ?? []);
  const loaded = computed(() => envQuery.data.value !== undefined);

  /** The app-global selection, or null when none is active ("No environment"). */
  const activeEnvironment = computed<ApiEnvironment | null>(
    () => environments.value.find((e) => e.isActive) ?? null,
  );

  /** '' when no environment is active — the same convention SetActiveEnvironment's own id arg
   *  uses, and what control.httpSend's environmentId will carry at send time. */
  const activeEnvironmentId = computed(() => activeEnvironment.value?.id ?? '');

  /** The active environment's colour for the request views' toolbar rail and head dot; 'none' with none
   *  active (the rail slot stays reserved). Always defined, so ViewChrome's `envColor` always drives the
   *  dot instead of falling through to a connection's colour, which an Api tab never has. */
  const activeEnvironmentColor = computed<PaletteColor>(
    () => activeEnvironment.value?.color ?? 'none',
  );

  /** Every list mutation refreshes this one key then reconciles: `reconcileEnvironments` evicts cached
   *  environment-scope variables queries whose owner is gone, for local mutations and remote pushes alike. */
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

  /** id '' selects "No environment". */
  async function setActiveEnvironment(id: string): Promise<boolean> {
    return surface.run(() => setActiveEnvironmentMutation.mutateAsync(id));
  }

  // ---- The per-tab environment override ----
  //
  // An incognito tab's environment pick lives here in memory and never touches `api_environments.is_active`;
  // switching environment is the main reason to open an incognito tab, so the selector stays enabled.
  // Absent until the user picks: an incognito tab inherits the app-wide selection at open time.
  const incognitoEnvByTab = new Map<string, string>(); // tabId → environment id ('' = none)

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

  /** In-memory when the tab is incognito, else the ordinary app-wide write (setActiveEnvironment). */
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

  // Nothing else clears an incognito override; left after its environment is deleted (including in another
  // window), it kept substituting the deleted environment's plain values while Go resolved no secrets.
  // Skipped while `envQuery.data.value` is undefined, so an unloaded list never wipes overrides.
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

  /** Applies a whole-list environment order. Returns whether it saved. */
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

  /** Removes the environment's file. Deleting the active one leaves none active, and its open
   *  column leaves the Variables tab with the next list. */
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

  /** Copies the environment file under a free name; the copy is never active. */
  async function duplicateEnvironment(id: string): Promise<ApiEnvironment | undefined> {
    let env: ApiEnvironment | undefined;
    await surface.run(async () => {
      env = await duplicateEnvironmentMutation.mutateAsync(id);
    });
    return env;
  }

  // ---- the environments surface ----
  //
  // `openEnvironments()` is the one entry point; it opens (or focuses) the environments tab. No explicit
  // list refresh: the observer above is always live.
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

// ---- the gated reveal and the history popover ----
//
// What a query cache cannot hold: reveal/history failure messages, the gated reveal and the history
// popover. They reach each other (`revealHistoryEntry` into `setVariableSetError`), so they share one
// store. Rows are query data (`useVariableRows`, `useVariableMatrix`).

interface HistoryMenuState {
  open: boolean;
  variableId: string | null;
  entries: ApiVariableHistoryEntry[];
}

// ---- the merged value/secret cache, shared by both protocols ----
//
// Pure functions over rows, not store members: every caller already holds its rows (a `useVariableRows`
// `.data`, or a `loadVariableRows`/`getQueryData` read) and passes them in.

/** A duplicate name within one scope resolves first-wins by sort_order: the caller's rows are already in
 *  that order, so the first row claiming a name wins and later same-named rows are skipped. */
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
    merged.set(name, entry); // environment wins over collection (D2), regardless of within-scope order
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
  // Awaits the tree and environments queries first (cache-first; a fetch only happens
  // before either store's own app-lifetime observer has resolved once) — closes the "tree not
  // loaded yet" gap at send/describe time, rather than reading whatever the store happened to have
  // synchronously.
  await Promise.all([loadCollectionsTree(), loadEnvironments()]);
  return {
    collectionId: useCollectionsStore().collectionIdFor({ itemId }),
    environmentId: useVariablesStore().environmentIdForTab(tabId),
  };
}

/** Shared by views/httprequest/state.ts, views/grpcrequest/state.ts and (via variableCompletion.ts) both
 *  request views. Awaiting `loadVariableRows` means a send after an invalidation always refetches first,
 *  so stale plain values never substitute. */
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
  /** A reveal or history failure's message, shown by the Variables tab. */
  const error = ref<string | null>(null);

  registerTabRuntimeCleanup(() => {
    // A stale reveal left behind by one tab must never let a different, later-opened tab (or a
    // later-opened Copy as curl dialog) trust it in place of its own re-auth gate.
    clearRevealed();
  });

  function setVariableSetError(message: string | null): void {
    error.value = message;
  }

  // ---- the gated reveal ----

  /** A revealed variable's plaintext by variable id: transient, cleared on dialog close, never written to
   *  tab state or a collection row. The one place a secret's plaintext exists in the renderer. Shared with
   *  state/curl.ts's reveal loop (`revealSecretValues` calls `revealVariable`), so `clearRevealed` is a
   *  store method: every dialog that can populate this map must be able to clear it, or a stale entry
   *  could let a later dialog trust it in place of its own re-auth gate. Returned as a named property
   *  (not toRefs-spread) like `variableSetRuntime`/`listCache`, for the dynamic-key Record.
   */
  const revealedValues = reactive<Record<string, string>>({});

  const revealedValuesExpiry = createRevealExpiry(revealedValues);

  /** Drops every revealed secret's plaintext from memory, called by every dialog/popover close path that
   *  can populate `revealedValues` (`closeVariablesDialog` here, `closeCopyAsCurlDialog` in curl.ts). Dropped,
   *  not scrubbed: JS cannot zero a string. Also cancels this id's grace-expiry timer so a delayed callback
   *  cannot fire against a map a later reveal repopulated. */
  function clearRevealed(): void {
    for (const id of Object.keys(revealedValues)) delete revealedValues[id];
    revealedValuesExpiry.clearAll();
  }

  /** Drops one variable's revealed plaintext, e.g. after its value was replaced. */
  function forgetRevealed(id: string): void {
    delete revealedValues[id];
    revealedValuesExpiry.clear(id);
  }

  /** Runs over http/reveal.ts's shared recurse-once switch, used here and by `revealHistoryEntry`.
   *
   *  `onError` is required: there is no singleton dialog error field to fall back to (a variable-set view
   *  writes into its tab's runtime via `setVariableSetError`; the Copy as curl loop, http/state/curl.ts,
   *  has its own error sink). */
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

  /** A revealed history entry's plaintext, keyed by history entry id — the same transient-map
   *  discipline revealedValues follows, cleared when the popover closes. Returned as a named
   *  property directly, same reasoning as the other Record-shaped fields above. */
  const revealedHistoryValues = reactive<Record<string, string>>({});

  // Re-mask a revealed prior value when its grace expires: a popover left open (or torn down without its
  // `@close`, see `openHistoryMenu`) would otherwise hold a decrypted history value indefinitely.
  // Same grace and discipline as `revealedValues`.
  const revealedHistoryValuesExpiry = createRevealExpiry(revealedHistoryValues);

  function clearRevealedHistory(): void {
    for (const id of Object.keys(revealedHistoryValues)) delete revealedHistoryValues[id];
    revealedHistoryValuesExpiry.clearAll();
  }

  /** VariablesMatrix.vue's popover is `v-if`-gated on `historyMenuState.variableId === row.id`, so moving
   *  from one cell's history to another's unmounts the first without firing `@close`, and
   *  `closeHistoryMenu` never runs for it. Clearing here before the new state lands closes that gap.
   *
   *  Guarded against a second call landing before the first's `variablesHistory` await resolves: a stale
   *  first reply would otherwise overwrite `entries` with the wrong row's history. `variableId` is
   *  captured up front and the write commits only if nothing (a newer open, or a close) has changed it. */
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
