import { QueryClient, type QueryKey } from '@tanstack/vue-query';

// Query keys: flat `[domain, ...ids]` tuples. One factory, two profiles; data stays fresh forever
// (`staleTime: Infinity`) since reads are push-invalidated; refetch-on-mount queries say
// `staleTime: 0`.
// desktop (`remote: false`): local Go process, so failures are real: no retry, no refocus
// refetch, `networkMode: 'always'`.
// remote (phone UI over HTTP): one retry, refetch on refocus and reconnect, pauses offline;
// writes carry idempotency keys.
// `gcTime` only for a bounded-cardinality key, each use naming its removal; input-keyed keys
// keep the 5 min default.
export const KEEP_WHILE_OPEN = Number.POSITIVE_INFINITY;

export function createQueryClient({ remote }: { remote: boolean }): QueryClient {
  const networkMode = remote ? 'online' : 'always';
  return new QueryClient({
    defaultOptions: {
      queries: remote
        ? {
            networkMode,
            retry: 1,
            refetchOnWindowFocus: true,
            refetchOnReconnect: true,
            staleTime: Number.POSITIVE_INFINITY,
          }
        : {
            networkMode,
            retry: false,
            refetchOnWindowFocus: false,
            refetchOnReconnect: false,
            staleTime: Number.POSITIVE_INFINITY,
          },
      mutations: { networkMode },
    },
  });
}

// Desktop client, exported so non-component code can invalidate; main.ts hands it to
// VueQueryPlugin.
export const queryClient = createQueryClient({ remote: false });

/**
 * Refetches a key after a push or a write. The second invalidate covers a fetch already in flight,
 * which invalidateQueries skips when inactive.
 */
export async function refreshQuery(queryKey: QueryKey): Promise<void> {
  const inFlight = queryClient.getQueryCache().find({ queryKey, exact: true })?.promise;
  await queryClient.invalidateQueries({ queryKey, exact: true });
  if (inFlight) {
    // Only settling matters; the fetch's own caller reports a failure.
    await inFlight.then(
      () => undefined,
      () => undefined,
    );
    await queryClient.invalidateQueries({ queryKey, exact: true });
  }
}
