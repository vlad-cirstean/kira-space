import { useMutation, useQuery } from '@tanstack/vue-query';
import { tryOnScopeDispose } from '@vueuse/core';
import { queryClient } from '@workbench/state/queryClient';
import { type MaybeRefOrGetter, toValue } from 'vue';
import { control } from '../bridge/control';

// Kept variables live in backend memory. The store push (`kira:kept:changed`) is the only change
// signal, so each observer listens while alive.
const KEPT_KEY = ['keptVars'] as const;

export function useKeptVars() {
  const off = control.onKeptChanged(
    () => void queryClient.invalidateQueries({ queryKey: KEPT_KEY }),
  );
  tryOnScopeDispose(off);
  return useQuery(
    () => ({ queryKey: [...KEPT_KEY, 'list'], queryFn: () => control.keptList() }),
    queryClient,
  );
}

/** Full value, fetched once `enabled` turns on. Not cached past the view. */
export function useKeptValue(id: MaybeRefOrGetter<string>, enabled: MaybeRefOrGetter<boolean>) {
  return useQuery(
    () => ({
      queryKey: [...KEPT_KEY, 'value', toValue(id)],
      queryFn: () => control.keptValue(toValue(id)),
      enabled: toValue(enabled),
      gcTime: 0,
    }),
    queryClient,
  );
}

export function useClearKept() {
  return useMutation(
    {
      mutationFn: (ids: string[] | 'all') =>
        ids === 'all' ? control.keptClearAll() : control.keptClear(ids),
      onSettled: () => queryClient.invalidateQueries({ queryKey: KEPT_KEY }),
    },
    queryClient,
  );
}

/** Removes one value a held result keeps; refetches the held result, whose keep list shrank. */
export function useDropStaged(requestId: () => string) {
  return useMutation(
    {
      mutationFn: (name: string) => control.keptDropStaged(requestId(), name),
      onSettled: () =>
        queryClient.invalidateQueries({ queryKey: ['dbMcpPendingResponse', requestId()] }),
    },
    queryClient,
  );
}
