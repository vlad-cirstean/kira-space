import type {
  ApiAgentEnvironment,
  ApiConfigView,
  ApiFileDetail,
  ApiFormResult,
  ApiSecretOwner,
  ApiUnlockResult,
  ApiVariableEdit,
} from '@shared/domain/apiConfig';
import type { EffectiveVariable, Environment } from '@shared/domain/environments';
import type { ApiVariable, VariableScope } from '@shared/domain/variables';
import type { ApiDataChange } from '@shared/protocol/events';
import { useMutation, useQueries, useQuery } from '@tanstack/vue-query';
import { computed, type MaybeRefOrGetter, toValue } from 'vue';
import type { FormEdit } from '../config/configForm';
import { KEEP_WHILE_OPEN, queryClient, refreshQuery } from '../state/queryClient';
import { useEnvironmentsModule } from './module';

// Environment server state: the list, each owner's variable rows, what a send reads, and the config
// files' status. The host turns each push into `applyDataChange`.

// ---- keys ----

export const environmentsKey = ['environments'] as const;
export const environmentsConfigKey = ['environmentsConfig'] as const;
const agentAccessKey = ['environmentsAgentAccess'] as const;
const effectiveRoot = ['environmentsEffective'] as const;

export function environmentVariablesKey(scope: VariableScope, ownerId: string) {
  return ['environmentVariables', scope, ownerId] as const;
}

export function effectiveKey(collectionId: string, environmentId: string) {
  return [...effectiveRoot, collectionId, environmentId] as const;
}

const fileKey = (file: string) => [...environmentsConfigKey, 'file', file] as const;

// ---- query options ----

export function environmentsQueryOptions() {
  return {
    queryKey: environmentsKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<Environment[]> => useEnvironmentsModule().list(),
  };
}

function configQueryOptions() {
  return {
    queryKey: environmentsConfigKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiConfigView> => useEnvironmentsModule().configView(),
  };
}

function agentAccessQueryOptions() {
  return {
    queryKey: agentAccessKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiAgentEnvironment[]> => useEnvironmentsModule().agentAccess(),
  };
}

function variablesQueryOptions(scope: VariableScope, ownerId: string) {
  return {
    queryKey: environmentVariablesKey(scope, ownerId),
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiVariable[]> => useEnvironmentsModule().variables(scope, ownerId),
  };
}

function effectiveQueryOptions(collectionId: string, environmentId: string) {
  return {
    queryKey: effectiveKey(collectionId, environmentId),
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<EffectiveVariable[]> =>
      useEnvironmentsModule().effective(collectionId, environmentId),
  };
}

// ---- loaders for code outside components: cache-first, refetch when invalidated ----

export function loadEnvironments(): Promise<Environment[]> {
  return queryClient.query(environmentsQueryOptions());
}

/** `[]` for an empty owner id, with no fetch. */
export function loadVariableRows(scope: VariableScope, ownerId: string): Promise<ApiVariable[]> {
  if (ownerId === '') return Promise.resolve([]);
  return queryClient.query(variablesQueryOptions(scope, ownerId));
}

/**
 * What a send in the collection reads when `environmentId` is the caller's: Go applies the
 * collection's binding. A scratch send has no collection and reads `environmentId` as given.
 */
export function loadEffective(
  collectionId: string,
  environmentId: string,
): Promise<EffectiveVariable[]> {
  return queryClient.query(effectiveQueryOptions(collectionId, environmentId));
}

// ---- reconcile and push ----

/** After the list refreshes: evict variables queries of gone environments. */
export function reconcileEnvironments(): void {
  const list = queryClient.getQueryData<Environment[]>(environmentsKey);
  if (!list) return;
  const ids = new Set(list.map((e) => e.id));
  for (const query of queryClient
    .getQueryCache()
    .findAll({ queryKey: ['environmentVariables', 'environment'] })) {
    if (!ids.has(query.queryKey[2] as string)) {
      queryClient.removeQueries({ queryKey: query.queryKey, exact: true });
    }
  }
}

/** Drops cached variables of collections that are gone. */
export function reconcileCollectionVariables(collectionIds: ReadonlySet<string>): void {
  for (const query of queryClient
    .getQueryCache()
    .findAll({ queryKey: ['environmentVariables', 'collection'] })) {
    if (!collectionIds.has(query.queryKey[2] as string)) {
      queryClient.removeQueries({ queryKey: query.queryKey, exact: true });
    }
  }
}

/** What a send reads changes with any list, binding, variable or file change. */
export function invalidateEffective(): Promise<void> {
  return queryClient.invalidateQueries({ queryKey: effectiveRoot });
}

/**
 * One push of the environments or API channel: the kinds both modules share. Resolves once the
 * affected queries are fresh.
 */
export async function applyDataChange(change: ApiDataChange): Promise<void> {
  switch (change.kind) {
    case 'variables':
      await refreshQuery(environmentVariablesKey(change.scope, change.ownerId));
      await invalidateEffective();
      return;
    case 'environments':
      await Promise.all([refreshQuery(environmentsKey), refreshQuery(agentAccessKey)]);
      reconcileEnvironments();
      await invalidateEffective();
      return;
    case 'config':
      await Promise.all([refreshQuery(environmentsConfigKey), refreshQuery(agentAccessKey)]);
      await invalidateEffective();
      return;
    default:
      return;
  }
}

// ---- composables (components only, dynamic keys) ----

export function useEnvironmentsList() {
  return useQuery(environmentsQueryOptions(), queryClient);
}

export function useVariableRows(scope: VariableScope, ownerId: MaybeRefOrGetter<string>) {
  return useQuery(
    () => ({
      ...variablesQueryOptions(scope, toValue(ownerId)),
      enabled: toValue(ownerId) !== '',
    }),
    queryClient,
  );
}

/** What a send reads, for a panel or a completion list. */
export function useEffective(
  collectionId: MaybeRefOrGetter<string>,
  environmentId: MaybeRefOrGetter<string>,
) {
  return useQuery(
    () => effectiveQueryOptions(toValue(collectionId), toValue(environmentId)),
    queryClient,
  );
}

/**
 * The editor's data: the collection default's rows and each environment's, one query per owner so
 * an edit refetches one file.
 */
export function useVariableMatrix(
  collectionId: MaybeRefOrGetter<string>,
  environmentIds: MaybeRefOrGetter<readonly string[]>,
) {
  const results = useQueries(
    {
      queries: computed(() => [
        {
          ...variablesQueryOptions('collection', toValue(collectionId)),
          enabled: toValue(collectionId) !== '',
        },
        ...toValue(environmentIds).map((id) => variablesQueryOptions('environment', id)),
      ]),
    },
    queryClient,
  );
  const collection = computed<ApiVariable[]>(
    () => (results.value[0]?.data as ApiVariable[] | undefined) ?? [],
  );
  const environments = computed<Record<string, ApiVariable[]>>(() =>
    Object.fromEntries(
      toValue(environmentIds).map((id, i) => [
        id,
        (results.value[i + 1]?.data as ApiVariable[] | undefined) ?? [],
      ]),
    ),
  );
  return { collection, environments };
}

// ---- config files and secrets ----

/** Config file validity and referenced secret names. Never carries a value. */
export function useConfig() {
  return useQuery(configQueryOptions(), queryClient);
}

/** Environments sharing variables with agents: names and allowed hosts, never a value. */
export function useAgentAccess() {
  return useQuery(agentAccessQueryOptions(), queryClient);
}

export function useSetSecret() {
  return useMutation(
    {
      mutationFn: (args: { owner: ApiSecretOwner; name: string; value: string }) =>
        useEnvironmentsModule().setSecret(args.owner, args.name, args.value),
      // The variables hold the typed secret: keep no cached copy once unobserved.
      gcTime: 0,
      onSuccess: (view: ApiConfigView) => queryClient.setQueryData(environmentsConfigKey, view),
    },
    queryClient,
  );
}

export function useDeleteSecret() {
  return useMutation(
    {
      mutationFn: (args: { owner: ApiSecretOwner; name: string }) =>
        useEnvironmentsModule().deleteSecret(args.owner, args.name),
      onSuccess: (view: ApiConfigView) => queryClient.setQueryData(environmentsConfigKey, view),
    },
    queryClient,
  );
}

/** One collection or environment file's text and hash. */
export function useFile(file: MaybeRefOrGetter<string | null>) {
  return useQuery(() => {
    const name = toValue(file);
    return {
      queryKey: fileKey(name ?? ''),
      enabled: name !== null,
      queryFn: (): Promise<ApiFileDetail> => useEnvironmentsModule().file(name ?? ''),
    };
  }, queryClient);
}

export function useSaveFile() {
  return useMutation(
    {
      mutationFn: (args: { file: string; text: string; baseHash: string }) =>
        useEnvironmentsModule().saveFile(args.file, args.text, args.baseHash),
      onSuccess: (detail: ApiFileDetail) => {
        queryClient.setQueryData(fileKey(detail.file), detail);
        return queryClient.invalidateQueries({ queryKey: environmentsConfigKey, exact: true });
      },
    },
    queryClient,
  );
}

/** Applies form edits to draft text and decodes it; stateless, writes nothing. */
export function useFileForm(file: MaybeRefOrGetter<string>) {
  const mutation = useMutation(
    {
      mutationFn: (args: { text: string; edits: FormEdit[] }): Promise<ApiFormResult> =>
        useEnvironmentsModule().form(toValue(file), args.text, args.edits),
    },
    queryClient,
  );
  return (text: string, edits: FormEdit[]) => mutation.mutateAsync({ text, edits });
}

// ---- variable edits ----

/** Refreshes what a variable edit touched: the view and its named files. */
async function applyEditedView(view: ApiConfigView, edits: ApiVariableEdit[]): Promise<void> {
  queryClient.setQueryData(environmentsConfigKey, view);
  const owners = new Map(edits.map((e) => [`${e.scope}:${e.ownerId}`, e]));
  await Promise.all([
    ...[...owners.values()].map((e) =>
      refreshQuery(environmentVariablesKey(e.scope as VariableScope, e.ownerId)),
    ),
    refreshQuery(agentAccessKey),
  ]);
  await invalidateEffective();
}

/**
 * One call for any number of edits. Plain calls, not a mutation: secret values must not sit in a
 * mutation cache.
 */
export async function editVariables(edits: ApiVariableEdit[]): Promise<void> {
  await applyEditedView(await useEnvironmentsModule().edit(edits), edits);
}

/** Unlock goes through the reveal gate; the outcome says whether it ran. */
export async function unlockVariables(
  edits: ApiVariableEdit[],
  confirmed: boolean,
): Promise<ApiUnlockResult['outcome']> {
  const result = await useEnvironmentsModule().unlock(edits, confirmed);
  if (result.outcome === 'done' && result.view) await applyEditedView(result.view, edits);
  return result.outcome;
}
