import { QueryClient } from '@tanstack/vue-query';

// Query keys: flat `[domain, ...ids]` tuples. One factory, two profiles; data stays fresh forever
// (`staleTime: Infinity`) since reads are push-invalidated; refetch-on-mount queries say
// `staleTime: 0`.
// local (`remote: false`): failures are real: no retry, no refocus refetch,
// `networkMode: 'always'`.
// remote (phone UI over HTTP): one retry, refetch on refocus and reconnect, pauses offline;
// writes carry idempotency keys.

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

export const queryClient = createQueryClient({ remote: false });
