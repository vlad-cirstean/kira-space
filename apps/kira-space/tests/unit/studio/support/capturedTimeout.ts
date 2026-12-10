/** Runs `run` with the minutes-long reveal-grace timer captured; `fire` triggers it by hand. */
export function withCapturedTimeout<T>(run: (fire: () => void) => Promise<T>): Promise<T> {
  const realSetTimeout = globalThis.setTimeout;
  let captured: { fn: () => void; ms: number } | null = null;
  // Only the minutes-long reveal grace is captured; any other timer in the window runs for real.
  (globalThis as { setTimeout: typeof setTimeout }).setTimeout = ((
    fn: () => void,
    ms?: number,
    ...rest: unknown[]
  ) => {
    if ((ms ?? 0) < 60_000) return realSetTimeout(fn, ms, ...rest);
    captured = { fn, ms: ms as number };
    return 0 as unknown as ReturnType<typeof setTimeout>;
  }) as typeof setTimeout;
  const fire = () => {
    if (!captured) throw new Error('setTimeout was never called');
    captured.fn();
  };
  return run(fire).finally(() => {
    globalThis.setTimeout = realSetTimeout;
  });
}
