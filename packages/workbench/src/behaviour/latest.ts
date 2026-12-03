import { errorText } from '../bridge/codedError';

export type LatestRequestOutcome<T> =
  | { readonly status: 'ok'; readonly value: T }
  | { readonly status: 'stale' }
  | { readonly status: 'error'; readonly message: string };

/**
 * "One request in flight, latest wins", `DetailState`/`WorkingDetailState`'s shared sequencing: a
 * new `run()` aborts whatever is in flight. Aborting alone is not enough (an abort racing a
 * resolution can still resolve, and not every invalidating state change calls `run()` again), so
 * `isStillCurrent`, the caller's identity check (e.g. "still the selected sha, for this repo"), is
 * re-checked right before a response is committed. `abort()` is separate for "cancel with nothing
 * new to show" (closing the pane, disposing the state).
 */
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

/**
 * The shared frame around an ad-hoc `AbortController` field (abort previous, new controller,
 * `loading = true`, request, apply-or-set-error, `finally` reset) that `reviewFiles.ts`'s
 * `#loadFiles`/`#loadDiff` and `reviewComments.ts`'s `#load` repeated. `setLoading` mirrors the
 * original `finally`: only the run still current when it settles flips loading off, so a superseded
 * run's late `finally` never clobbers a newer run's flag.
 */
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
