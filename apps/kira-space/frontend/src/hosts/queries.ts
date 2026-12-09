import type { HostFields, HostView } from '@shared/domain/hosts';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { createSharedComposable } from '@vueuse/core';
import { queryClient } from '@workbench/state/queryClient';
import { computed, onScopeDispose, type Ref } from 'vue';
import { control } from '../bridge/control';
import { hostLinkDown } from './hostState';

const hostsKey = ['hosts'] as const;

// One query and one push subscription for every badge, row and indicator. A push carries the whole
// list; an in-flight list fetch would resolve later and overwrite it with a stale one. Exact, so
// the ops and build-log queries under the same prefix keep their fetches.
export const useHostsQuery = createSharedComposable(() => {
  const query = useQuery({ queryKey: hostsKey, queryFn: () => control.hostsList() }, queryClient);
  const off = control.onHostsChanged((list) => {
    void queryClient
      .cancelQueries({ queryKey: hostsKey, exact: true })
      .then(() => queryClient.setQueryData(hostsKey, list));
  });
  onScopeDispose(off);
  return query;
});

/** The host a task runs in; undefined while the list loads or after the host was removed. */
export function useHostOf(hostId: () => string | undefined): Ref<HostView | undefined> {
  const hosts = useHostsQuery();
  return computed(() => hosts.data.value?.find((h) => h.id === hostId()));
}

/** The host and whether its link is down (offline or reconnecting); a task without one is up. */
export function useHostLink(hostId: () => string | undefined) {
  const host = useHostOf(hostId);
  return { host, down: computed(() => !!host.value && hostLinkDown(host.value.state)) };
}

// Each call publishes the new list, success or failure, so no mutation touches the cache.
export function useHostMutations() {
  const opts = <A, R>(mutationFn: (a: A) => Promise<R>) => ({ mutationFn });
  return {
    add: useMutation(
      opts((f: HostFields) => control.hostsAdd(f)),
      queryClient,
    ),
    update: useMutation(
      opts((a: { id: string; fields: HostFields }) => control.hostsUpdate(a.id, a.fields)),
      queryClient,
    ),
    remove: useMutation(
      opts((id: string) => control.hostsRemove(id)),
      queryClient,
    ),
    build: useMutation(
      opts((id: string) => control.hostsBuild(id)),
      queryClient,
    ),
    start: useMutation(
      opts((id: string) => control.hostsStart(id)),
      queryClient,
    ),
    stop: useMutation(
      opts((id: string) => control.hostsStop(id)),
      queryClient,
    ),
    recreate: useMutation(
      opts((id: string) => control.hostsRecreate(id)),
      queryClient,
    ),
    askStopAll: useMutation(
      { mutationFn: (id: string) => control.workAskStopAll(id) },
      queryClient,
    ),
  };
}

/** The build output of one host, refreshed once a second while an image builds. */
export function useHostBuildLog(id: () => string, building: () => boolean) {
  return useQuery(
    {
      queryKey: computed(() => ['hosts', 'buildLog', id()]),
      queryFn: () => control.hostsBuildLog(id()),
      staleTime: 0,
      gcTime: 0,
      refetchInterval: () => (building() ? 1000 : false),
    },
    queryClient,
  );
}

/** The routed git ops of a host. The host's state keys the query, so a reconnect (replayed ops) and
 * a drop both fetch again. */
export function useHostOps(hostId: () => string | undefined) {
  const host = useHostOf(hostId);
  return useQuery(
    {
      queryKey: computed(() => ['hosts', 'ops', hostId(), host.value?.state]),
      queryFn: () => control.hostsOps(hostId() ?? ''),
      enabled: () => !!hostId() && !!host.value,
      staleTime: 0,
    },
    queryClient,
  );
}
