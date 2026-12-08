// Re-masks every transient revealed-secret map when its reveal grace expires, not only on dialog
// close.

import { useTimeoutFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';

/**
 * Keyed expiry scheduler over one reactive string map: `schedule(key)` arms or re-arms a timer,
 * `clear(key)` cancels one timer, `drop(key)` also deletes the entry, `clearAll()` drops every
 * entry and cancels every timer. Timers are per instance.
 */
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

  function drop(key: string): void {
    delete map[key];
    clear(key);
  }

  function clearAll(): void {
    for (const key of Object.keys(map)) delete map[key];
    for (const key of Object.keys(timers)) clear(key);
  }

  return { schedule, clear, drop, clearAll };
}
