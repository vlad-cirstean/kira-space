import { type ShallowRef, shallowRef } from 'vue';

/** Shape of `ops.ts`'s confirm-dialog slots: a `pending` ref the dialog watches, a stashed
 * resolver, `ask()` and `resolve()`. */
export interface PendingSlot<P, R> {
  readonly pending: ShallowRef<P | undefined>;
  /** A second `ask()` replaces `pending` and leaves the first Promise pending forever. */
  ask(value: P): Promise<R>;
  resolve(result: R): void;
  /** For "no longer applies" (repo switch, disposal): without it a mid-dialog switch leaves
   * the Promise pending, the stale dialog open and `busy` stuck. */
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
