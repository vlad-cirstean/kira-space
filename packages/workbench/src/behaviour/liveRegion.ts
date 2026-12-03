import { useTimeoutFn } from '@vueuse/core';
import { type Ref, ref } from 'vue';
import { TIMING } from './timing';

/** One polite live region; `announce` clears then sets after `TIMING.reannounce`, since Chromium
 * batches a same-frame clear and set to nothing. */
function createRegion(): { text: Ref<string>; announce: (message: string) => void } {
  const text = ref('');
  let pending = '';
  const { start } = useTimeoutFn(
    () => {
      text.value = pending;
    },
    TIMING.reannounce,
    { immediate: false },
  );
  function announce(message: string): void {
    pending = message;
    text.value = '';
    start();
  }
  return { text, announce };
}

export function useLiveRegion(): { text: Ref<string>; announce: (message: string) => void } {
  return createRegion();
}

// The app-level polite region, one per shell (`AppLiveRegion.vue`): announces async outcomes with
// no visible home (a menu copy, a failed load).
const appRegion = createRegion();

export function announceApp(message: string): void {
  appRegion.announce(message);
}

export const appAnnouncement: Ref<string> = appRegion.text;
