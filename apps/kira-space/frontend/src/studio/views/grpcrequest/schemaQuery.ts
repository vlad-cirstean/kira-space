import type { GrpcMetadataState, GrpcMetaPairWire, GrpcSchemaWire } from '@shared/domain/grpc';
import { newUuid } from '@shared/ids';
import { useQuery } from '@tanstack/vue-query';
import { refDebounced } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { loadEffective } from '@workbench/environments/queries';
import { useEnvironmentsStore } from '@workbench/environments/store';
import { KEEP_WHILE_OPEN, queryClient } from '@workbench/state/queryClient';
import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';
import { computed, type MaybeRefOrGetter, toValue, watch } from 'vue';
import type { GrpcRequestTabRecord } from '../../../state/tabDomain';
import { useCollectionsStore } from '../../api/state/collections';
import { sendEnvironmentId, splitEffective } from '../../api/state/effectiveForSend';
import { control } from '../../bridge/control';
import { resolveWithDynamic } from '../shared/request/resolve';
import { resolveGrpcTabState } from './resolve';

// Resolved schema for a request source. Keys hold the raw `target` template (no secret), so a
// variables change invalidates all.

export interface GrpcSchemaSource {
  mode: 'reflection' | 'proto';
  target: string;
  tlsEnabled: boolean;
  caFile: string;
  serverName: string;
  protoPath: string;
  importPaths: string[];
  metadata: GrpcMetadataState[];
  collectionId: string;
  environmentId: string;
  /**
   * False while a saved tab's collection id is unknown; fetching would key on '' and refetch later.
   */
  ready: boolean;
}

export function grpcSchemaSourceFor(tab: GrpcRequestTabRecord): GrpcSchemaSource {
  const { state } = tab;
  const collections = useCollectionsStore();
  const environments = useEnvironmentsStore();
  return {
    mode: state.descriptorMode,
    target: state.target,
    tlsEnabled: state.tlsMode === 'tls',
    caFile: state.caFile,
    serverName: state.serverName,
    protoPath: state.protoPath,
    importPaths: state.importPaths,
    metadata: state.metadata,
    collectionId: collections.collectionIdFor(state),
    environmentId: sendEnvironmentId(
      environments.environments,
      collections.collectionIdFor(state),
      state.environment,
      environments.overrideFor(tab.id),
    ),
    ready: state.itemId === null || collections.loaded,
  };
}

export function grpcSchemaKey(source: GrpcSchemaSource) {
  if (source.mode === 'proto') {
    return ['grpcSchema', 'proto', source.protoPath, source.importPaths.join('\0')] as const;
  }
  const names = source.metadata
    .filter((m) => m.enabled && m.name.trim() !== '')
    .map((m) => m.name)
    .join('\0');
  return [
    'grpcSchema',
    'reflection',
    source.target,
    source.tlsEnabled,
    source.caFile,
    source.serverName,
    names,
    source.collectionId,
    source.environmentId,
  ] as const;
}

function isComplete(source: GrpcSchemaSource): boolean {
  return source.mode === 'reflection' ? source.target !== '' : source.protoPath !== '';
}

/** Describe has no message field: only target and metadata resolve. */
async function describeSchema(
  source: GrpcSchemaSource,
  reload: boolean,
  signal?: AbortSignal,
): Promise<GrpcSchemaWire> {
  let target = source.target;
  let metadata: GrpcMetaPairWire[] = [];
  if (source.mode === 'reflection') {
    const { values, secretNames } = splitEffective(
      await loadEffective(source.collectionId, source.environmentId),
    );
    const fields = { target: source.target, metadata: source.metadata, message: '' };
    const resolved = await resolveWithDynamic((dynamic) =>
      resolveGrpcTabState(fields, values, secretNames, dynamic),
    );
    target = resolved.target;
    metadata = resolved.metadata;
  }
  // A listener added after an abort never fires; bail before dialling.
  signal?.throwIfAborted();
  const opId = newUuid();
  signal?.addEventListener(
    'abort',
    () => fireAndForget(control.opsCancel(opId), 'cancelSchemaQuery'),
    { once: true },
  );
  return control.grpcDescribe({
    descriptorMode: source.mode,
    target,
    tls: { enabled: source.tlsEnabled, caFile: source.caFile, serverName: source.serverName },
    metadata,
    protoPath: source.protoPath,
    importPaths: source.importPaths,
    collectionId: source.collectionId,
    environmentId: source.environmentId,
    reload,
    opId,
  });
}

// Schemas stay while their tab is open; a key goes when its tab leaves the source or closes, unless
// another observer reads it.
const keyByTab = new Map<string, readonly unknown[]>();

function dropSchemaKey(key: readonly unknown[]): void {
  const query = queryClient.getQueryCache().find({ queryKey: key, exact: true });
  if (query && query.getObserversCount() === 0) {
    queryClient.removeQueries({ queryKey: key, exact: true });
  }
}

registerTabRuntimeCleanup((tabId) => {
  const key = keyByTab.get(tabId);
  keyByTab.delete(tabId);
  if (key) dropSchemaKey(key);
});

/** The tab's schema, fetched once its source is complete and debounced per keystroke. */
export function useGrpcSchema(tab: MaybeRefOrGetter<GrpcRequestTabRecord>) {
  const source = computed(() => grpcSchemaSourceFor(toValue(tab)));
  const debounced = refDebounced(source, TIMING.search);
  const query = useQuery(() => {
    const s = debounced.value;
    return {
      queryKey: grpcSchemaKey(s),
      queryFn: ({ signal }) => describeSchema(s, false, signal),
      enabled: s.ready && isComplete(s),
      gcTime: KEEP_WHILE_OPEN,
    };
  }, queryClient);
  watch(
    () => JSON.stringify(grpcSchemaKey(debounced.value)),
    () => {
      const id = toValue(tab).id;
      const prev = keyByTab.get(id);
      const key = grpcSchemaKey(debounced.value);
      keyByTab.set(id, key);
      if (prev && JSON.stringify(prev) !== JSON.stringify(key)) dropSchemaKey(prev);
    },
    { immediate: true, flush: 'post' },
  );

  /** Go invalidates its descriptor cache on `reload`; the reply replaces this key's data. */
  async function reload(): Promise<void> {
    const s = debounced.value;
    await queryClient
      .fetchQuery({
        queryKey: grpcSchemaKey(s),
        queryFn: ({ signal }) => describeSchema(s, true, signal),
        staleTime: 0,
      })
      .catch(() => {
        // Error state is set by the query.
      });
  }

  return {
    schema: computed(() => query.data.value ?? null),
    loading: computed(() => query.isFetching.value),
    error: computed(() => query.error.value?.message ?? null),
    reload,
  };
}
