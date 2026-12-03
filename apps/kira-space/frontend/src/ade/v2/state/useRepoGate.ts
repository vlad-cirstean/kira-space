import { OpAborted } from './adeOps';
import { useAdeRepoGateStore } from './adeRepoGate';

/** Bridge refusal code for a work start on a task with no repo. */
const isTaskNoRepo = (err: unknown): boolean =>
  typeof err === 'object' && err !== null && (err as { code?: unknown }).code === 'E_TASK_NO_REPO';

/** Asks for a repo before a start, and after a stale-board refusal. */
export function useRepoGate() {
  const gate = useAdeRepoGateStore();

  /** Runs `call`; on E_TASK_NO_REPO (stale board) asks for a repo, then retries once. Cancel or
   * other errors rethrow. */
  async function retryAfterRepo<T>(taskId: string, call: () => Promise<T>): Promise<T> {
    try {
      return await call();
    } catch (err) {
      if (!isTaskNoRepo(err) || !(await gate.ask(taskId))) throw err;
      return call();
    }
  }

  /** With `needsRepo` asks for a repo first; false when the user cancels. */
  async function ensureRepo(taskId: string, needsRepo: boolean): Promise<boolean> {
    return !needsRepo || (await gate.ask(taskId));
  }

  /** As `run`, but an op: on E_TASK_NO_REPO it ends, asks for a repo, starts a fresh op. False on
   * failure or cancel. */
  async function opAfterRepo(
    taskId: string,
    call: () => Promise<unknown>,
    startOp: (fn: () => Promise<unknown>) => Promise<boolean>,
  ): Promise<boolean> {
    let refused = false;
    const ok = await startOp(async () => {
      try {
        await call();
      } catch (err) {
        if (!isTaskNoRepo(err)) throw err;
        refused = true;
        throw new OpAborted();
      }
    });
    if (!refused) return ok;
    if (!(await gate.ask(taskId))) return false;
    return startOp(call);
  }

  return { ensureRepo, retryAfterRepo, opAfterRepo };
}
