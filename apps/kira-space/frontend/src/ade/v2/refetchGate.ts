import type { QueryClient, QueryKey } from '@tanstack/vue-query';

/** Single-flight refetch for push signals: idle refetches at once; signals during a fetch mark it
 * dirty and one more follows. Never cancels a running fetch; waits out one it did not start. */
export function createRefetchGate(queryClient: QueryClient, queryKey: QueryKey) {
  let running = false;
  let dirty = false;

  async function pump(): Promise<void> {
    running = true;
    try {
      do {
        dirty = false;
        const foreign = queryClient.getQueryCache().find({ queryKey, exact: true });
        if (foreign?.state.fetchStatus === 'fetching') {
          try {
            await foreign.promise;
          } catch {
            // Its failure is the query's to report; the gate still owes a fetch.
          }
          dirty = true;
          continue;
        }
        await queryClient.invalidateQueries({ queryKey, exact: true }, { cancelRefetch: false });
      } while (dirty);
    } finally {
      running = false;
    }
  }

  return {
    signal(): void {
      if (running) {
        dirty = true;
        return;
      }
      void pump();
    },
  };
}
