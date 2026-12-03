// Re-masks every transient revealed-secret map when its reveal grace expires, not only when the dialog closes.
// Shared by `revealedValues`, `revealedHistoryValues` (variables.ts) and `copyAsCurlDialogState.revealedSecretValues` (curl.ts).

import { useTimeoutFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';

/** Keyed expiry scheduler over one reactive string map: `schedule(key)` arms or re-arms a timer deleting `map[key]` after the grace; `clear(key)` cancels one timer without touching the map (for a caller deleting the key itself, so a stale callback cannot hit a repopulated map); `clearAll()` cancels all.
 * Timers are private per instance, so two maps never clobber each other. */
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
