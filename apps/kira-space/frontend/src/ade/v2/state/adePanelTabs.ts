import { defineStore } from 'pinia';
import { ref } from 'vue';

export type TaskPanelTab = 'main' | 'details' | 'sessions';

// In memory only; entries of tasks and branches that left the board are pruned.
export const useAdePanelTabsStore = defineStore('adePanelTabs', () => {
  const taskTabs = ref<Record<string, TaskPanelTab>>({});
  const branchTabs = ref<Record<string, string>>({});
  const sessionIds = ref<Record<string, string>>({});
  /** Scope (branch id, else task id) whose Sessions tab should take the keyboard once it shows. */
  const agentFocus = ref<string | null>(null);

  const taskTab = (taskId: string): TaskPanelTab => taskTabs.value[taskId] ?? 'main';
  const branchTab = (branchId: string): string => branchTabs.value[branchId] ?? 'details';
  const sessionOf = (taskId: string): string | null => sessionIds.value[taskId] ?? null;

  function setTaskTab(taskId: string, tab: TaskPanelTab): void {
    taskTabs.value[taskId] = tab;
  }
  function setBranchTab(branchId: string, tab: string): void {
    branchTabs.value[branchId] = tab;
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

  function prune(taskIds: ReadonlySet<string>, branchIds: ReadonlySet<string>): void {
    dropMissing(taskTabs.value, taskIds);
    dropMissing(sessionIds.value, taskIds);
    dropMissing(branchTabs.value, branchIds);
  }

  return {
    taskTabs,
    branchTabs,
    sessionIds,
    agentFocus,
    taskTab,
    branchTab,
    sessionOf,
    setTaskTab,
    setBranchTab,
    selectSession,
    requestAgentFocus,
    takeAgentFocus,
    prune,
  };
});
