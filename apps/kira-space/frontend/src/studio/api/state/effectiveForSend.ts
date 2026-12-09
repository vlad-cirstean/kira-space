import { BINDING_ACTIVE, type Binding, type EffectiveVariable } from '@shared/domain/environments';
import { loadEffective, loadEnvironments, useEffective } from '@workbench/environments/queries';
import { resolveEnvironmentId, useEnvironmentsStore } from '@workbench/environments/store';
import { type ComputedRef, computed } from 'vue';
import { useTabsStore } from '../../../state/tabs';
import { patchGrpcRequestTabState, patchHttpRequestTabState } from '../tabs';
import { loadCollectionsTree } from './apiQueries';
import { useCollectionsStore } from './collections';

// What a request reads: Go computes the effective variables (collection defaults over the bound
// environment); the renderer only substitutes plain values and names secrets.

/**
 * Where a request's binding lives: a saved request follows its collection, a scratch tab its own
 * state.
 */
export function requestBinding(collectionId: string, scratchBinding: Binding): Binding {
  if (collectionId === '') return scratchBinding;
  return useCollectionsStore().collectionRecord(collectionId)?.environment ?? BINDING_ACTIVE;
}

/**
 * The environment id sent with a request. A collection send passes the caller's active one (Go
 * applies the collection binding); a scratch send passes the environment its binding names.
 */
export function sendEnvironmentId(
  list: Parameters<typeof resolveEnvironmentId>[0],
  collectionId: string,
  scratchBinding: Binding,
  override: string | undefined,
): string {
  return resolveEnvironmentId(
    list,
    collectionId === '' ? scratchBinding : BINDING_ACTIVE,
    override,
  );
}

/** Plain values by name, and the names of secrets (never their values). */
export function splitEffective(rows: readonly EffectiveVariable[]): {
  values: Record<string, string>;
  secretNames: string[];
} {
  const values: Record<string, string> = {};
  const secretNames: string[] = [];
  for (const row of rows) {
    if (row.isSecret) secretNames.push(row.name);
    else values[row.name] = row.value;
  }
  return { values, secretNames };
}

function scratchBindingOf(tabId: string): Binding {
  const tab = useTabsStore().tabs.find((t) => t.id === tabId);
  if (tab && (tab.kind === 'http-request' || tab.kind === 'grpc-request')) {
    return tab.state.environment;
  }
  return BINDING_ACTIVE;
}

/**
 * Shared by both request states: awaiting the loaders means a send after an invalidation refetches
 * first, so a stale plain value never substitutes.
 */
export async function effectiveForSend(
  tabId: string,
  itemId: string | null,
): Promise<{
  collectionId: string;
  environmentId: string;
  values: Record<string, string>;
  secretNames: string[];
}> {
  // Cache-first; closes the "tree not loaded yet" gap at send time.
  const [, list] = await Promise.all([loadCollectionsTree(), loadEnvironments()]);
  const collectionId = useCollectionsStore().collectionIdFor({ itemId });
  const environmentId = sendEnvironmentId(
    list,
    collectionId,
    scratchBindingOf(tabId),
    useEnvironmentsStore().overrideFor(tabId),
  );
  const rows = await loadEffective(collectionId, environmentId);
  return { collectionId, environmentId, ...splitEffective(rows) };
}

/** A request view's environment: the binding, the id it reads, and the effective variables. */
export function useRequestEnvironment(
  tab: () => { id: string; itemId: string | null; environment: Binding },
): {
  collectionId: ComputedRef<string>;
  binding: ComputedRef<Binding>;
  environmentId: ComputedRef<string>;
  rows: ComputedRef<EffectiveVariable[]>;
} {
  const store = useEnvironmentsStore();
  const collections = useCollectionsStore();
  const collectionId = computed(() => collections.collectionIdFor(tab()));
  const binding = computed(() => requestBinding(collectionId.value, tab().environment));
  // What the request reads for display: the binding's own environment.
  const environmentId = computed(() => store.environmentIdFor(binding.value, tab().id));
  const sendId = computed(() =>
    sendEnvironmentId(
      store.environments,
      collectionId.value,
      tab().environment,
      store.overrideFor(tab().id),
    ),
  );
  const query = useEffective(collectionId, sendId);
  const rows = computed(() => query.data.value ?? []);
  return { collectionId, binding, environmentId, rows };
}

/**
 * Where a picked binding is written: a saved request's collection, or a scratch tab's own state.
 */
export async function selectBinding(
  tabId: string,
  collectionId: string,
  binding: Binding,
): Promise<void> {
  if (collectionId !== '') {
    await useCollectionsStore().setCollectionEnvironment(collectionId, binding);
    return;
  }
  const tab = useTabsStore().tabs.find((t) => t.id === tabId);
  if (tab?.kind === 'http-request') patchHttpRequestTabState(tabId, { environment: binding });
  else if (tab?.kind === 'grpc-request') patchGrpcRequestTabState(tabId, { environment: binding });
}
