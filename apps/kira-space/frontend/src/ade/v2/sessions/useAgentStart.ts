import { errorText } from '@workbench/bridge/codedError';
import { useLaunchOpener } from '../dialog/useLaunchOpener';
import { useStartTask } from '../queries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeOpsStore } from '../state/adeOps';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import { useServicesGate } from '../state/useServicesGate';
import { isPreparing, useSetupWait } from '../state/useSetupWait';
import type { Launch } from '../wire';

/** The one launch-and-open sequence for a task agent: services gate, op row, terminal open,
 * Sessions tab; a refusal lands in the panel's action error and selects the task. */
export function useAgentStart() {
  const ui = useAdeBoardUiStore();
  const failures = useAdeTaskFailuresStore();
  const ops = useAdeOpsStore();
  const opener = useLaunchOpener();
  const startTaskCall = useStartTask();
  const { ensureServices } = useServicesGate();

  /** A start behind a fresh worktree's prepare script repeats until the worktree is ready. */
  async function whenPrepared(call: () => Promise<Launch>): Promise<Launch> {
    try {
      return await call();
    } catch (err) {
      if (!isPreparing(err)) throw err;
    }
    return new Promise<Launch>((resolve, reject) => {
      const wait = useSetupWait(async () => {
        try {
          const launch = await call();
          wait.stop();
          resolve(launch);
        } catch (err) {
          if (isPreparing(err)) return;
          wait.stop();
          reject(err);
        }
      });
      wait.start();
    });
  }

  async function run(
    taskId: string,
    branchId: string,
    call: () => Promise<Launch>,
    opId = `launch:${branchId}`,
  ): Promise<void> {
    try {
      if (!(await ensureServices(taskId))) return;
    } catch (err) {
      failures.actionError[taskId] = errorText(err);
      ui.select(taskId);
      return;
    }
    const ok = await ops.run({ id: opId, kind: 'launch', taskId, branchId }, async () => {
      const launch = await whenPrepared(call);
      await opener.open(launch);
      ui.openSession({ taskId, branchId, sessionId: launch.sessionId });
    });
    if (!ok) ui.select(taskId);
  }

  /** Starts the task's orchestrator: no branch needed. */
  function startTask(taskId: string): Promise<void> {
    return run(
      taskId,
      '',
      () => startTaskCall.mutateAsync({ taskId, provider: '' }),
      `launch:task:${taskId}`,
    );
  }

  return { run, startTask };
}
