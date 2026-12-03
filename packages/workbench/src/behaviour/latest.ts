import { errorText } from '../bridge/codedError';

export type LatestRequestOutcome<T> =
  | { readonly status: 'ok'; readonly value: T }
  | { readonly status: 'stale' }
  | { readonly status: 'error'; readonly message: string };

/** Latest request wins: `run()` aborts the previous; re-check `isStillCurrent` before commit, since
 * an abort can race a resolution. */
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

/** Shared abort-previous request frame: `setLoading` clears loading only for the current run, so a
 * late `finally` never clobbers a newer flag. */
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
