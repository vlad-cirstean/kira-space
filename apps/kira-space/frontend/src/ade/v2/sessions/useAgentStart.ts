import { errorText } from '@workbench/bridge/codedError';
import { useLaunchOpener } from '../dialog/useLaunchOpener';
import { useStartTask } from '../queries';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { useAdeOpsStore } from '../state/adeOps';
import { useAdeTaskFailuresStore } from '../state/adeTaskFailures';
import { useServicesGate } from '../state/useServicesGate';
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
      const launch = await call();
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
