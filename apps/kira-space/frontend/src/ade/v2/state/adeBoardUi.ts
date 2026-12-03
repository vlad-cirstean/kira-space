import { usePersistedState } from '@workbench/behaviour/persisted';
import { defineStore } from 'pinia';
import { ref } from 'vue';
import type { OpenSessionEvent } from '../wire';
import { useAdePanelTabsStore } from './adePanelTabs';

// Board view state. Plan toggles persist per window profile; the rest stays in memory.
export type AdeView = 'plan' | 'later' | 'needs' | 'agents' | 'workflows' | 'repos';

export const useAdeBoardUiStore = defineStore('adeBoardUi', () => {
  const tabs = useAdePanelTabsStore();
  const view = ref<AdeView>('plan');
  const selectedTaskId = ref<string | null>(null);
  const selectedBranchId = ref<string | null>(null);
  /** Explicit open: Sessions tab shows this session, even if stopped. */
  const revealSessionId = ref<string | null>(null);
  /** Days of history shown beyond the settings window after a Go to. */
  const historyReach = ref<number | null>(null);
  /** Inline edit open on a task row; the task menu sets it too. */
  const rowEdit = ref<{ taskId: string; field: 'title' | 'estimate' } | null>(null);
  /** See error: branch panel scrolls to its Worktree setup block. */
  const focusSetup = ref(false);
  /** See log: branch panel opens its Last rebase log. */
  const focusRebaseLog = ref(false);
  /** Task whose agent Run dialog is open. */
  const runTaskId = ref<string | null>(null);
  /** Inputs of a failed Run start, offered on the task's next open. */
  const runDrafts = ref<Record<string, { message: string; names: Record<string, string> }>>({});
  /** Last failed step action per task, shown until the next attempt. */
  const actionError = ref<Record<string, string>>({});
  /** Needs page's All sessions list is open. */
  const showAllSessions = ref(false);
  const showAllItems = usePersistedState('kira.ade.showAllItems', false);
  const showHistory = usePersistedState('kira.ade.showHistory', false);

  function select(taskId: string | null): void {
    selectedTaskId.value = taskId;
    selectedBranchId.value = null;
  }

  function selectBranch(taskId: string, branchId: string): void {
    selectedTaskId.value = taskId;
    selectedBranchId.value = branchId;
  }

  function openTask(taskId: string): void {
    view.value = 'plan';
    select(taskId);
  }

  /** Selects a session's task or branch and opens its Sessions tab. */
  function openSession(e: OpenSessionEvent): void {
    view.value = 'plan';
    if (e.branchId) selectBranch(e.taskId, e.branchId);
    else select(e.taskId);
    tabs.requestAgentFocus(e.branchId ?? e.taskId);
    if (e.branchId) tabs.setBranchTab(e.branchId, 'sessions');
    else tabs.setTaskTab(e.taskId, 'sessions');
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
    selectedBranchId,
    revealSessionId,
    historyReach,
    runTaskId,
    runDrafts,
    rowEdit,
    focusSetup,
    focusRebaseLog,
    actionError,
    showAllSessions,
    showAllItems,
    showHistory,
    select,
    selectBranch,
    openTask,
    openSession,
    openSessions,
  };
});
