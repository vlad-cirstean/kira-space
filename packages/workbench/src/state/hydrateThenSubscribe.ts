/** Subscribes before awaiting the snapshot so no mid-await broadcast is lost; events carry whole
 * state, latest wins. A failed snapshot unsubscribes, rethrows. */
export async function hydrateThenSubscribe<T>(opts: {
  snapshot(): Promise<T>;
  subscribe(cb: (value: T) => void): () => void;
  apply(value: T): void;
}): Promise<() => void> {
  let live = false;
  let pushed: { value: T } | null = null;
  const unsubscribe = opts.subscribe((value) => {
    if (live) opts.apply(value);
    else pushed = { value };
  });
  try {
    opts.apply(await opts.snapshot());
  } catch (err) {
    unsubscribe();
    throw err;
  }
  live = true;
  const latest = pushed as { value: T } | null;
  if (latest) opts.apply(latest.value);
  return unsubscribe;
}

/** Re-hydrates on each call: drops the previous subscription first, then hydrates afresh. */
export function rehydrator<T>(
  opts: Parameters<typeof hydrateThenSubscribe<T>>[0],
): () => Promise<void> {
  let current: (() => void) | null = null;
  return async () => {
    current?.();
    // Cleared before awaiting: a throw mid-await must not leave a stale unsubscribe to run twice.
    current = null;
    current = await hydrateThenSubscribe(opts);
  };
}
