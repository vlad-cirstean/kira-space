import { usePersistedState } from '@workbench/behaviour/persisted';
import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { OpenSessionEvent } from '../wire';
import { useAdePanelTabsStore } from './adePanelTabs';

// Board view state. Plan toggles persist per window profile; the rest stays in memory.
export type AdeView = 'plan' | 'later' | 'agents' | 'workflows' | 'repos';

export const useAdeBoardUiStore = defineStore('adeBoardUi', () => {
  const tabs = useAdePanelTabsStore();
  const view = ref<AdeView>('plan');
  const selectedTaskId = ref<string | null>(null);
  /** Explicit open: Sessions tab shows this session, even if stopped. */
  const revealSessionId = ref<string | null>(null);
  /** Days of history shown beyond the settings window after a Go to. */
  const historyReach = ref<number | null>(null);
  /** Inline edit open on a task row; the task menu sets it too. */
  const rowEdit = ref<{ taskId: string; field: 'title' | 'estimate' } | null>(null);
  /** Main tab Branches section scrolls to this row, or to its Worktree setup block. */
  const revealBranch = ref<{ branchId: string; setup: boolean } | null>(null);
  /** Task whose agent Run dialog is open. */
  const runTaskId = ref<string | null>(null);
  const showAllItems = usePersistedState('kira.ade.showAllItems', false);
  const showHistory = usePersistedState('kira.ade.showHistory', false);
  /** Opened branch folds (`${view}:${taskId}`); in memory, so each launch starts folded. */
  const branchFoldOpen = ref(new Set<string>());

  function select(taskId: string | null): void {
    selectedTaskId.value = taskId;
  }

  function foldOpen(foldView: 'card' | 'panel', taskId: string): boolean {
    return branchFoldOpen.value.has(`${foldView}:${taskId}`);
  }

  function setFoldOpen(foldView: 'card' | 'panel', taskId: string, open: boolean): void {
    const next = new Set(branchFoldOpen.value);
    if (open) next.add(`${foldView}:${taskId}`);
    else next.delete(`${foldView}:${taskId}`);
    branchFoldOpen.value = next;
  }

  /** Opens the task's Main tab at one of its branch rows. */
  function showBranch(taskId: string, branchId: string, setup = false): void {
    view.value = 'plan';
    select(taskId);
    tabs.setTaskTab(taskId, 'main');
    revealBranch.value = { branchId, setup };
  }

  function openTask(taskId: string): void {
    view.value = 'plan';
    select(taskId);
  }

  /** Selects a session's task and opens its Sessions tab. */
  function openSession(e: OpenSessionEvent): void {
    view.value = 'plan';
    select(e.taskId);
    tabs.requestAgentFocus(e.taskId);
    tabs.setTaskTab(e.taskId, 'sessions');
    tabs.selectSession(e.taskId, e.sessionId);
    revealSessionId.value = e.sessionId;
  }

  function openSessions(taskId: string): void {
    if (view.value !== 'later') view.value = 'plan';
    select(taskId);
    tabs.requestAgentFocus(taskId);
    tabs.setTaskTab(taskId, 'sessions');
  }

  return {
    view,
    selectedTaskId,
    revealSessionId,
    historyReach,
    runTaskId,
    rowEdit,
    revealBranch,
    showAllItems,
    showHistory,
    foldOpen,
    setFoldOpen,
    select,
    showBranch,
    openTask,
    openSession,
    openSessions,
  };
});
