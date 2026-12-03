import { createSharedComposable, useIntervalFn, useNow } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';

/** One 30 s clock for every relative-time row, not a timer per row. */
export const useSharedNow = createSharedComposable(() =>
  useNow({ scheduler: (cb) => useIntervalFn(cb, TIMING.clockTickSlow) }),
);
