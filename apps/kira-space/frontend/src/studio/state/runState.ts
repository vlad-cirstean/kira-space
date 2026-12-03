import { useIntervalFn } from '@vueuse/core';
import { TIMING } from '@workbench/behaviour/timing';
import { defineStore } from 'pinia';
import { type ComputedRef, computed, ref, watchEffect } from 'vue';
import { useOpsStore } from '../../state/ops';
import { pinia } from '../../state/pinia';

export interface RunStateVm {
  status: 'idle' | 'running' | 'error';
  elapsedMs: number | null;
}

const IDLE: RunStateVm = { status: 'idle', elapsedMs: null };

// One shared ticker for the app, not a per-view setInterval: it runs only while an op is running, so RunState.vue's ring/elapsed time never leaks a timer when a view unmounts mid-run (tests/e2e/leaks.spec.ts).
const useRunStateStore = defineStore('runState', () => {
  const now = ref(Date.now());
  const ticker = useIntervalFn(
    () => {
      now.value = Date.now();
    },
    TIMING.runTick,
    { immediate: false },
  );

  const opsStore = useOpsStore();

  watchEffect(() => {
    const running = opsStore.records.some((r) => r.status === 'running');
    if (running && !ticker.isActive.value) {
      now.value = Date.now();
      ticker.resume();
    } else if (!running && ticker.isActive.value) {
      ticker.pause();
    }
  });

  // A ring + elapsed time in the toolbar that started the work, never a bar across the view. Idle keeps the last op's duration in the same slot so the toolbar never reflows on the next run; driven by the tab's most recent op (opsStore is live-streamed via control.onOpUpdate).
  function runStateFor(tabId: string): RunStateVm {
    // opsStore.records is newest-started-first (state/ops.ts), so a plain `.find` picks the last-started of two concurrent ops on a tab: a fast op (page read) finishing first reads as idle while a slower sibling (Σ) still runs, and the ring goes dark mid-query.
    // Prefer a running record over any newer finished one (is anything for this tab still waiting on the server); fall back to the newest record when none runs.
    const record =
      opsStore.records.find((r) => r.tabId === tabId && r.status === 'running') ??
      opsStore.records.find((r) => r.tabId === tabId);
    if (!record) return IDLE;
    if (record.status === 'running') {
      return { status: 'running', elapsedMs: now.value - new Date(record.startedAt).getTime() };
    }
    if (record.status === 'error') return { status: 'error', elapsedMs: record.durationMs };
    return { status: 'idle', elapsedMs: record.durationMs };
  }

  return { runStateFor };
});

// This call runs at import time, before `app.use(pinia)`, so the explicit instance is required (state/pinia.ts header) for the ticker's watchEffect to start as soon as the module loads.
useRunStateStore(pinia);

export function useRunState(tabId: () => string | null | undefined): ComputedRef<RunStateVm> {
  return computed(() => {
    const id = tabId();
    return id ? useRunStateStore().runStateFor(id) : IDLE;
  });
}
