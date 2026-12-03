import { useIntervalFn } from '@vueuse/core';
import type { ComponentPublicInstance } from 'vue';
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue';

export interface PendingDecisionSource {
  pendingId: () => string | null | undefined;
  expiresAtMs: () => number | undefined;
}

// Keys on the request id: a `pending !== null` boolean never re-fires when the queue goes A to B.
export function usePendingDecision(source: PendingDecisionSource) {
  const denyButton = useTemplateRef<ComponentPublicInstance>('denyButton');
  const now = ref(Date.now());

  // Perf: the dialog is always mounted, so a plain onMounted interval ticks forever;
  // `useIntervalFn` follows the request id.
  const { pause: pauseTick, resume: resumeTick } = useIntervalFn(
    () => {
      now.value = Date.now();
    },
    1000,
    { immediate: false },
  );

  watch(
    () => source.pendingId() ?? null,
    (id) => {
      if (id) {
        now.value = Date.now();
        resumeTick();
        // Deny is the default focus: Enter on an approval prompt must not grant access.
        void nextTick().then(() => denyButton.value?.$el?.focus());
      } else {
        pauseTick();
      }
    },
    { immediate: true },
  );

  const remainingSeconds = computed(() => {
    const expires = source.expiresAtMs();
    if (expires === undefined) return 0;
    return Math.max(0, Math.ceil((expires - now.value) / 1000));
  });

  return { denyButton, remainingSeconds };
}
