import { type ShallowRef, shallowRef } from 'vue';

/** Shared shape of `ops.ts`'s confirm-dialog slots: a `pending` ref the dialog watches, a stashed resolver, `ask()`
 *  and `resolve()`. */
export interface PendingSlot<P, R> {
  readonly pending: ShallowRef<P | undefined>;
  /** Sets `pending` and returns a Promise settled by `resolve()` or `abandon()`. A second `ask()` replaces `pending`
   *  and leaves the first Promise pending forever. */
  ask(value: P): Promise<R>;
  resolve(result: R): void;
  /** Clears `pending` and settles the in-flight `ask()` with `cancelValue`, named separately from `resolve` for "no
   *  longer applies" (repo switch, disposal). Without it a mid-dialog switch leaves the Promise pending, the stale
   *  dialog open over the new repo, and `busy` stuck. No-op when nothing is pending. */
  abandon(cancelValue: R): void;
}

export function createPendingSlot<P, R>(): PendingSlot<P, R> {
  const pending: ShallowRef<P | undefined> = shallowRef(undefined);
  let resolveFn: ((result: R) => void) | undefined;

  function settle(result: R): void {
    pending.value = undefined;
    const resolve = resolveFn;
    resolveFn = undefined;
    resolve?.(result);
  }

  return {
    pending,
    ask(value: P): Promise<R> {
      pending.value = value;
      return new Promise((resolve) => {
        resolveFn = resolve;
      });
    },
    resolve: settle,
    abandon: settle,
  };
}
