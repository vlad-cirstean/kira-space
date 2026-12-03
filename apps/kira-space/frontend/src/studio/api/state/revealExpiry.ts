// Every transient "revealed secret plaintext" map must re-mask itself once the reveal grace it came
// from has expired, not only when the dialog/popover that populated it closes. The timer bookkeeping
// lives here so `revealedValues`, `revealedHistoryValues` (variables.ts) and
// `copyAsCurlDialogState.revealedSecretValues` (curl.ts) share one grace.

import { useTimeoutFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';

/** A keyed expiry scheduler over one reactive `Record<string, string>` map: `schedule(key)` arms (or
 *  re-arms) a timer that deletes `map[key]` after the grace window; `clear(key)` cancels one
 *  entry's timer without touching the map (for a caller about to delete the key itself, e.g. a
 *  whole-map reset, so the delayed callback cannot fire against a map a later reveal repopulated);
 *  `clearAll()` cancels every outstanding timer. One instance per map: timers are private to the
 *  instance, so two reveal maps never clobber each other even with overlapping key spaces. */
export function createRevealExpiry(map: Record<string, string>) {
  const timers: Record<string, ReturnType<typeof useTimeoutFn>> = {};

  function clear(key: string): void {
    timers[key]?.stop();
    delete timers[key];
  }

  function schedule(key: string): void {
    clear(key);
    const timer = useTimeoutFn(
      () => {
        delete timers[key];
        delete map[key];
      },
      TIMING.revealGrace,
      { immediate: false },
    );
    timers[key] = timer;
    timer.start();
  }

  function clearAll(): void {
    for (const key of Object.keys(timers)) clear(key);
  }

  return { schedule, clear, clearAll };
}
