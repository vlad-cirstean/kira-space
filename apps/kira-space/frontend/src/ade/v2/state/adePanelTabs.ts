import { defineStore } from 'pinia';
import { ref } from 'vue';

export type TaskPanelTab = 'main' | 'activity' | 'sessions';

// In memory only; entries of tasks that left the board are pruned.
export const useAdePanelTabsStore = defineStore('adePanelTabs', () => {
  const taskTabs = ref<Record<string, TaskPanelTab>>({});
  const sessionIds = ref<Record<string, string>>({});
  /** Task id whose Sessions tab takes the keyboard once shown. */
  const agentFocus = ref<string | null>(null);

  const taskTab = (taskId: string): TaskPanelTab => taskTabs.value[taskId] ?? 'main';
  const sessionOf = (taskId: string): string | null => sessionIds.value[taskId] ?? null;

  function setTaskTab(taskId: string, tab: TaskPanelTab): void {
    taskTabs.value[taskId] = tab;
  }
  function selectSession(taskId: string, sessionId: string): void {
    sessionIds.value[taskId] = sessionId;
  }

  function requestAgentFocus(scope: string): void {
    agentFocus.value = scope;
  }
  /** True, and clears the request, when it was for scope. */
  function takeAgentFocus(scope: string): boolean {
    if (agentFocus.value !== scope) return false;
    agentFocus.value = null;
    return true;
  }

  function dropMissing(rec: Record<string, unknown>, keep: ReadonlySet<string>): void {
    for (const k of Object.keys(rec)) if (!keep.has(k)) delete rec[k];
  }

  function prune(taskIds: ReadonlySet<string>): void {
    dropMissing(taskTabs.value, taskIds);
    dropMissing(sessionIds.value, taskIds);
  }

  return {
    taskTabs,
    sessionIds,
    agentFocus,
    taskTab,
    sessionOf,
    setTaskTab,
    selectSession,
    requestAgentFocus,
    takeAgentFocus,
    prune,
  };
});
