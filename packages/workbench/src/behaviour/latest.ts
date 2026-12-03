import { errorText } from '../bridge/codedError';

export type LatestRequestOutcome<T> =
  | { readonly status: 'ok'; readonly value: T }
  | { readonly status: 'stale' }
  | { readonly status: 'error'; readonly message: string };

/** Latest request wins: `run()` aborts the previous. An abort can race a resolution, so
 * `isStillCurrent` is re-checked before commit. `abort()` cancels with nothing new to show. */
export function createLatestRequest<T>(isCancelled: (error: unknown) => boolean = () => false): {
  run(
    request: (signal: AbortSignal) => Promise<T>,
    isStillCurrent: () => boolean,
  ): Promise<LatestRequestOutcome<T>>;
  abort(): void;
} {
  let controller: AbortController | undefined;

  return {
    async run(request, isStillCurrent) {
      controller?.abort();
      const own = new AbortController();
      controller = own;
      try {
        const value = await request(own.signal);
        if (controller !== own || !isStillCurrent()) return { status: 'stale' };
        return { status: 'ok', value };
      } catch (error) {
        if (isCancelled(error)) return { status: 'stale' };
        if (controller !== own || !isStillCurrent()) return { status: 'stale' };
        return { status: 'error', message: errorText(error) };
      } finally {
        if (controller === own) controller = undefined;
      }
    },
    abort(): void {
      controller?.abort();
    },
  };
}

export type LatestRequest<T> = ReturnType<typeof createLatestRequest<T>>;

/** Shared abort-previous request frame. `setLoading` flips loading off only for the run
 * still current, so a superseded run's late `finally` never clobbers a newer run's flag. */
export async function runLatest<T>(
  latest: LatestRequest<T>,
  opts: {
    request: (signal: AbortSignal) => Promise<T>;
    stillCurrent: () => boolean;
    onResult: (value: T) => void;
    onError: (message: string) => void;
    setLoading?: (loading: boolean) => void;
  },
): Promise<void> {
  opts.setLoading?.(true);
  try {
    const outcome = await latest.run(opts.request, opts.stillCurrent);
    if (outcome.status === 'ok') opts.onResult(outcome.value);
    else if (outcome.status === 'error') opts.onError(outcome.message);
  } finally {
    if (opts.stillCurrent()) opts.setLoading?.(false);
  }
}
