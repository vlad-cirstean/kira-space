import { errorText } from '@workbench/bridge/codedError';
import { defineStore } from 'pinia';
import { reactive, ref } from 'vue';
import { useLaunchOpener } from '../dialog/useLaunchOpener';
import { useRestoreTask, useTakeOver } from '../queries';
import { useSessionViews } from '../sessions/useSessionViews';
import { useAdeBoardUiStore } from './adeBoardUi';
import { useAdeTaskFailuresStore } from './adeTaskFailures';
import { useServicesGate } from './useServicesGate';
import { isPreparing, useSetupWait } from './useSetupWait';

// Take over: continue a session in an interactive Claude Code terminal. One store: every surface
// shares its confirm and launch.
export const useAdeTakeOverStore = defineStore('adeTakeOver', () => {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const launchOpener = useLaunchOpener();
  const takeOverM = useTakeOver();
  const restoreM = useRestoreTask();
  const { sessions } = useSessionViews();
  const { ensureServices } = useServicesGate();

  /** Session ids with a take over in flight. */
  const pending = reactive(new Set<string>());

  /** The session whose take over waits for its worktree's prepare script, if any. */
  const waitingSession = ref<string | null>(null);
  const setupWait = useSetupWait(async () => {
    const id = waitingSession.value;
    if (!id) return setupWait.stop();
    const err = await launch(id);
    if (waitingSession.value !== id) return;
    if (err !== null) {
      const taskId = sessions.value.find((x) => x.id === id)?.taskId ?? '';
      if (taskId) failures.actionError[taskId] = err;
    }
    if (err !== null || !setupWait.waiting.value) cancelWait();
  });

  function cancelWait(): void {
    waitingSession.value = null;
    setupWait.stop();
  }

  /** Launches the take over; resolves an error message, `null` on success or while waiting. */
  async function launch(sessionId: string): Promise<string | null> {
    if (pending.has(sessionId)) return null;
    const s = sessions.value.find((x) => x.id === sessionId);
    pending.add(sessionId);
    try {
      const l = await takeOverM.mutateAsync({ sessionId, stopIfRunning: true });
      await launchOpener.open(l);
      ui.openSession({
        taskId: s?.taskId ?? '',
        branchId: s?.branchId ?? '',
        sessionId: l.sessionId,
      });
      if (waitingSession.value === sessionId) cancelWait();
      return null;
    } catch (err) {
      if (isPreparing(err)) {
        waitingSession.value = sessionId;
        setupWait.start();
        return null;
      }
      return errorText(err);
    } finally {
      pending.delete(sessionId);
    }
  }

  /** Takes over `sessionId`, asking first when its run is still running. */
  async function request(sessionId: string): Promise<void> {
    const s = sessions.value.find((x) => x.id === sessionId);
    if (s?.taskId && !(await ensureServices(s.taskId))) return;
    const taskId = s?.taskId ?? '';
    if (taskId) delete failures.actionError[taskId];
    const err = await launch(sessionId);
    if (err && taskId) failures.actionError[taskId] = err;
  }

  /** Resume in an archived task: restores the task to Later, then takes over the session. */
  async function resumeArchived(taskId: string, sessionId: string): Promise<void> {
    if (pending.has(sessionId)) return;
    delete failures.actionError[taskId];
    pending.add(sessionId);
    try {
      await restoreM.mutateAsync({ taskId });
    } catch (err) {
      failures.actionError[taskId] = errorText(err);
      return;
    } finally {
      pending.delete(sessionId);
    }
    const err = await launch(sessionId);
    if (err) failures.actionError[taskId] = err;
  }

  function cancel(): void {
    cancelWait();
  }

  return { pending, waitingSession, request, resumeArchived, cancel };
});
