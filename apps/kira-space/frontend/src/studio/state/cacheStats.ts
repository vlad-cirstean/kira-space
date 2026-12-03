import type { CacheStats } from '@shared/protocol/dataOps';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { data } from '../bridge/data';

export const useCacheStatsStore = defineStore('cacheStats', () => {
  const state = reactive({
    // Null until the first event: the status bar readout stays hidden, so a fresh launch never
    // flashes "0 B / 0%".
    stats: null as CacheStats | null,
  });

  let unsubscribe: (() => void) | null = null;

  function initCacheStats(): void {
    if (unsubscribe) return;
    unsubscribe = data.onCacheStats((stats) => {
      state.stats = stats;
    });
  }

  return { ...toRefs(state), initCacheStats };
});
