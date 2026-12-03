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

// One shared ticker, not a per-view setInterval: it runs only while an op runs, so unmounting
// mid-run leaks no timer.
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

  // Ring plus elapsed time in the starting toolbar; idle keeps the last duration so it never
  // reflows.
  function runStateFor(tabId: string): RunStateVm {
    // `opsStore.records` is newest-first, so `.find` would read a finished fast op as idle while a
    // sibling runs. Prefer a running record.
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

// Runs at import time before `app.use(pinia)`, so the explicit instance is required
// (state/pinia.ts).
useRunStateStore(pinia);

export function useRunState(tabId: () => string | null | undefined): ComputedRef<RunStateVm> {
  return computed(() => {
    const id = tabId();
    return id ? useRunStateStore().runStateFor(id) : IDLE;
  });
}
