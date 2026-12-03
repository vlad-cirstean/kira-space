import type { QueryClient, QueryKey } from '@tanstack/vue-query';

interface OptimisticContext<TData> {
  prev: TData | undefined;
}

/** Spread into `useMutation`: `onMutate` patches `key` via `patch(prev, vars)`, `onError`
 * rolls back and invalidates; `'settled'` also invalidates on success (no push channel). */
export function optimisticUpdate<TData, TVars>(
  qc: QueryClient,
  key: QueryKey,
  patch: (prev: TData, vars: TVars) => TData,
  opts: { invalidate?: 'error' | 'settled' } = {},
) {
  const restore = (ctx: OptimisticContext<TData> | undefined): void => {
    if (ctx?.prev) qc.setQueryData<TData>(key, ctx.prev);
  };
  return {
    onMutate: async (vars: TVars): Promise<OptimisticContext<TData>> => {
      await qc.cancelQueries({ queryKey: key, exact: true });
      const prev = qc.getQueryData<TData>(key);
      if (prev) qc.setQueryData<TData>(key, patch(prev, vars));
      return { prev };
    },
    onError: (_err: unknown, _vars: TVars, ctx: OptimisticContext<TData> | undefined): void => {
      restore(ctx);
      void qc.invalidateQueries({ queryKey: key, exact: true });
    },
    onSettled: (): void => {
      if (opts.invalidate === 'settled') void qc.invalidateQueries({ queryKey: key, exact: true });
    },
  };
}
