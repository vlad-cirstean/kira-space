import { defineStore } from 'pinia';
import { ref } from 'vue';

// Failed task actions, in memory only, pruned when a task leaves the board.
export const useAdeTaskFailuresStore = defineStore('adeTaskFailures', () => {
  /** Inputs of a failed Run start, offered on the task's next open. */
  const runDrafts = ref<Record<string, { message: string; names: Record<string, string> }>>({});
  /** Last failed step action per task, shown until the next attempt. */
  const actionError = ref<Record<string, string>>({});

  function prune(taskIds: ReadonlySet<string>): void {
    for (const rec of [runDrafts.value, actionError.value]) {
      for (const k of Object.keys(rec)) if (!taskIds.has(k)) delete rec[k];
    }
  }

  return { runDrafts, actionError, prune };
});
