import { QueryClient } from '@tanstack/vue-query';

// Query keys: flat `[domain, ...ids]` tuples. One factory, two profiles; both treat data as fresh
// forever (`staleTime: Infinity`) because reads are push-invalidated; a query that must refetch on
// mount says `staleTime: 0`.
// desktop (`remote: false`): queries hit the local Go process, so failures are real, not transient:
// no retry, no refocus refetch, `networkMode: 'always'` (webview `offline` events say nothing about
// the bridge).
// remote (phone UI over HTTP): one retry, refetch on refocus and reconnect, pauses offline; writes
// carry idempotency keys.
// `gcTime` for a bounded-cardinality key (singleton, app-wide list, or removed with its owner);
// every use names its removal. Input-keyed keys keep the 5 min default.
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

// Desktop client, exported so non-component code (stores, signal installers) can invalidate;
// main.ts hands it to VueQueryPlugin.
export const queryClient = createQueryClient({ remote: false });
