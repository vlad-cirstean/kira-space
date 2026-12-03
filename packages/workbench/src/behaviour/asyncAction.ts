import {
  type QueryClient,
  type UseMutationReturnType,
  useIsMutating,
  useMutation,
  useQueryClient,
} from '@tanstack/vue-query';
import { type ComputedRef, computed, shallowRef } from 'vue';
import { type CodedError, errorText, toCodedError } from '../bridge/codedError';

/** Pending and error come from a TanStack mutation, never a hand ref: `useMutationAction(m)`,
 * `useAsyncAction(fn)`, or `useTaskAction()` for one error surface over several writes. Never
 * wrap one mutation call in `useAsyncAction` (two observers for one write). Needs the app's
 * `VueQueryPlugin`. */
export interface AsyncAction<Args extends unknown[]> {
  /** `false` after a failure; never throws. */
  run: (...args: Args) => Promise<boolean>;
  pending: ComputedRef<boolean>;
  /** `describe(cause)`; null when none or hidden. */
  error: ComputedRef<string | null>;
  /** `toCodedError` of the failure, for code branches. */
  cause: ComputedRef<CodedError | null>;
  reset: () => void;
}

export interface AsyncActionOptions {
  /** Default `errorText`; null hides the failure (a cancel). */
  describe?: (err: unknown) => string | null;
  /** Only a Pinia store unit-tested without an app. */
  queryClient?: QueryClient;
}

function derive(
  failure: () => unknown,
  failed: () => boolean,
  describe: (err: unknown) => string | null,
): Pick<AsyncAction<never[]>, 'error' | 'cause'> {
  return {
    error: computed(() => (failed() ? describe(failure()) : null)),
    cause: computed(() => (failed() ? toCodedError(failure()) : null)),
  };
}

export function useAsyncAction<Args extends unknown[]>(
  action: (...args: Args) => Promise<unknown>,
  opts: AsyncActionOptions = {},
): AsyncAction<Args> & { fail: (err: unknown) => void } {
  // A thunk, so secrets are not kept as plain mutation `variables`. `always`: paused here, the
  // inner write's pending state would never show.
  const m = useMutation<unknown, unknown, () => Promise<unknown>>(
    { mutationFn: (task) => task(), networkMode: 'always', gcTime: 0 },
    opts.queryClient,
  );
  async function run(...args: Args): Promise<boolean> {
    try {
      await m.mutateAsync(() => action(...args));
      return true;
    } catch {
      return false;
    }
  }
  return {
    run,
    pending: computed(() => m.isPending.value),
    ...derive(
      () => m.error.value,
      () => m.isError.value,
      opts.describe ?? errorText,
    ),
    reset: m.reset,
    // `mutate` swallows the rejection; records a failure that happened outside the action.
    fail: (err) => m.mutate(() => Promise.reject(err)),
  };
}

let taskSurfaces = 0;

export function useTaskAction(
  opts: AsyncActionOptions = {},
): AsyncAction<[task: () => Promise<unknown>]> & { fail: (err: unknown) => void } {
  const client = opts.queryClient ?? useQueryClient();
  const mutationKey = ['taskAction', taskSurfaces++];
  // A mutation observer follows one run, so a later write would hide an earlier failure. The unique
  // key counts every run.
  const m = useMutation<unknown, unknown, () => Promise<unknown>>(
    { mutationKey, mutationFn: (task) => task(), networkMode: 'always', gcTime: 0 },
    client,
  );
  const running = useIsMutating({ mutationKey }, client);
  const failure = shallowRef<{ err: unknown } | null>(null);
  const describe = opts.describe ?? errorText;
  async function run(task: () => Promise<unknown>): Promise<boolean> {
    // The cache count is synchronous; the ref lags a notify batch.
    if (client.isMutating({ mutationKey }) === 0) failure.value = null;
    try {
      await m.mutateAsync(task);
      return true;
    } catch (err) {
      failure.value = { err };
      return false;
    }
  }
  return {
    run,
    pending: computed(() => running.value > 0),
    error: computed(() => (failure.value ? describe(failure.value.err) : null)),
    cause: computed(() => (failure.value ? toCodedError(failure.value.err) : null)),
    reset: () => {
      failure.value = null;
      m.reset();
    },
    fail: (err) => {
      failure.value = { err };
    },
  };
}

export function useMutationAction<TData, TVars>(
  mutation: UseMutationReturnType<TData, unknown, TVars, unknown>,
  opts: Pick<AsyncActionOptions, 'describe'> = {},
): AsyncAction<[vars: TVars]> {
  async function run(vars: TVars): Promise<boolean> {
    try {
      await mutation.mutateAsync(vars);
      return true;
    } catch {
      return false;
    }
  }
  return {
    run,
    pending: computed(() => mutation.isPending.value),
    ...derive(
      () => mutation.error.value,
      () => mutation.isError.value,
      opts.describe ?? errorText,
    ),
    reset: mutation.reset,
  };
}
