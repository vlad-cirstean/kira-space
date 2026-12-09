import type { PaletteColor } from '@shared/domain/color';
import {
  BINDING_ACTIVE,
  BINDING_OFF,
  type Binding,
  type Environment,
  environmentStem,
} from '@shared/domain/environments';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { defineStore } from 'pinia';
import { computed, reactive, watch } from 'vue';
import { useTaskAction } from '../behaviour/asyncAction';
import { queryClient, refreshQuery } from '../state/queryClient';
import { registerTabRuntimeCleanup } from '../state/tabRuntime';
import { useEnvironmentsModule } from './module';
import { environmentsKey, environmentsQueryOptions, reconcileEnvironments } from './queries';

/**
 * The environment id a binding reads over `list`. `override` is an incognito tab's own pick for the
 * active binding; undefined follows the app-wide one.
 */
export function resolveEnvironmentId(
  list: readonly Environment[],
  binding: Binding,
  override?: string,
): string {
  if (binding === BINDING_OFF) return '';
  if (binding === BINDING_ACTIVE) return override ?? list.find((e) => e.isActive)?.id ?? '';
  return list.find((e) => environmentStem(e) === binding)?.id ?? '';
}

// The environments the app holds, the one active selection, and each incognito tab's own pick.
// The list is TanStack Query's cache: the observer below lives as long as the store, so a refresh
// always has an active observer. `queryClient` is explicit because stores are created before the
// query plugin is installed and unit tests mount no app.

export const useEnvironmentsStore = defineStore('environments', () => {
  // A failed list mutation leaves the row as it was; this tells the user why.
  const surface = useTaskAction({ queryClient });
  const query = useQuery(environmentsQueryOptions(), queryClient);

  const environments = computed<Environment[]>(() => query.data.value ?? []);
  const loaded = computed(() => query.data.value !== undefined);
  /** The app-wide selection, or null for none. */
  const active = computed<Environment | null>(
    () => environments.value.find((e) => e.isActive) ?? null,
  );
  /** '' when none is active, as `setActive` takes it. */
  const activeId = computed(() => active.value?.id ?? '');

  function dismissError(): void {
    surface.reset();
  }

  /** Every list mutation refetches the list, then evicts what the list no longer names. */
  async function afterListChange(): Promise<void> {
    await refreshQuery(environmentsKey);
    reconcileEnvironments();
  }

  const setActiveMutation = useMutation(
    {
      mutationKey: ['environments', 'setActive'],
      mutationFn: (id: string) => useEnvironmentsModule().setActive(id),
      onSuccess: afterListChange,
    },
    queryClient,
  );

  /** '' selects no environment. */
  async function setActive(id: string): Promise<boolean> {
    return surface.run(() => setActiveMutation.mutateAsync(id));
  }

  // ---- the per-tab override ----
  //
  // An incognito tab on the active binding picks its own environment in memory, so switching
  // environment never moves the app-wide one. Absent until the user picks.
  // Reactive so every picker, head colour and variables panel follows a pick.
  const overrides = reactive(new Map<string, string>()); // tab id to environment id ('' = none)

  function overrideFor(tabId: string): string | undefined {
    return useEnvironmentsModule().isIncognito(tabId) ? overrides.get(tabId) : undefined;
  }

  function setOverride(tabId: string, id: string | null): void {
    if (id === null) overrides.delete(tabId);
    else overrides.set(tabId, id);
  }

  registerTabRuntimeCleanup((tabId) => {
    overrides.delete(tabId);
  });

  // An override naming a deleted environment would keep resolving it, in this window or another.
  // Skipped while the list is unloaded so a cold start never wipes overrides.
  watch(environments, (list) => {
    if (!loaded.value) return;
    const ids = new Set(list.map((e) => e.id));
    for (const [tabId, id] of overrides) {
      if (id !== '' && !ids.has(id)) overrides.delete(tabId);
    }
  });

  /** The environment a binding reads in a tab; '' reads none. */
  function environmentIdFor(binding: Binding, tabId = ''): string {
    return resolveEnvironmentId(environments.value, binding, overrideFor(tabId));
  }

  function environmentFor(binding: Binding, tabId = ''): Environment | null {
    const id = environmentIdFor(binding, tabId);
    return environments.value.find((e) => e.id === id) ?? null;
  }

  function colorFor(binding: Binding, tabId = ''): PaletteColor {
    return environmentFor(binding, tabId)?.color ?? 'none';
  }

  // ---- list mutations ----

  const createMutation = useMutation(
    {
      mutationKey: ['environments', 'create'],
      mutationFn: (args: { name: string; description: string; color: PaletteColor }) =>
        useEnvironmentsModule().create(args.name, args.description, args.color),
      onSuccess: afterListChange,
    },
    queryClient,
  );

  async function createEnvironment(
    name: string,
    description = '',
    color: PaletteColor = 'none',
  ): Promise<Environment | undefined> {
    let env: Environment | undefined;
    await surface.run(async () => {
      env = await createMutation.mutateAsync({ name, description, color });
    });
    return env;
  }

  const reorderMutation = useMutation(
    {
      mutationKey: ['environments', 'reorder'],
      mutationFn: (ids: string[]) => useEnvironmentsModule().reorder(ids),
      onSuccess: afterListChange,
    },
    queryClient,
  );

  /** Applies a whole-list order. Returns whether it saved. */
  async function reorderEnvironments(ids: readonly string[]): Promise<boolean> {
    return surface.run(() => reorderMutation.mutateAsync([...ids]));
  }

  const deleteMutation = useMutation(
    {
      mutationKey: ['environments', 'delete'],
      mutationFn: (id: string) => useEnvironmentsModule().remove(id),
      onSuccess: afterListChange,
    },
    queryClient,
  );

  /** Removes the file. Deleting the active one leaves none active. */
  async function deleteEnvironment(id: string): Promise<void> {
    await surface.run(async () => {
      await deleteMutation.mutateAsync(id);
    });
  }

  const duplicateMutation = useMutation(
    {
      mutationKey: ['environments', 'duplicate'],
      mutationFn: (id: string) => useEnvironmentsModule().duplicate(id),
      onSuccess: afterListChange,
    },
    queryClient,
  );

  /** Copies the file under a free name; the copy is never active. */
  async function duplicateEnvironment(id: string): Promise<Environment | undefined> {
    let env: Environment | undefined;
    await surface.run(async () => {
      env = await duplicateMutation.mutateAsync(id);
    });
    return env;
  }

  /** Opens or focuses the editor tab; a collection id points its default column. */
  function openEditor(collectionId?: string): void {
    useEnvironmentsModule().openEditor(collectionId);
  }

  return {
    error: surface.error,
    dismissError,
    environments,
    loaded,
    active,
    activeId,
    setActive,
    overrideFor,
    setOverride,
    environmentIdFor,
    environmentFor,
    colorFor,
    createEnvironment,
    reorderEnvironments,
    deleteEnvironment,
    duplicateEnvironment,
    openEditor,
  };
});
