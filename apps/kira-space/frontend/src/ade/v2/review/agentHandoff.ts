import { logError } from '@workbench/bridge/log';
import { onScopeDispose } from 'vue';
import { control } from '../../../bridge/control';
import { useTerminalsStore } from '../../../state/terminals';
import { agentTab, NO_SNAPSHOT } from '../sessions/agentTerminal';
import type { OpenReviewWindowResult, ReviewAgentMove, Session } from '../wire';

const MAX_SNAPSHOT_BYTES = 4 * 1024 * 1024;

/** The task's running orchestrator: a TUI session on no branch, as the desktop picks it. */
export function runningOrchestrator(
  sessions: readonly Session[],
  taskId: string,
): Session | undefined {
  return sessions
    .filter(
      (s) => s.taskId === taskId && s.mode === 'tui' && s.branchId === '' && s.state === 'running',
    )
    .reduce<Session | undefined>((a, b) => (a && a.startedAt >= b.startedAt ? a : b), undefined);
}

function release(terminalId: string): Promise<void> {
  return useTerminalsStore()
    .releaseTerminalMove(terminalId)
    .catch((err: unknown) => logError('review', 'terminal release failed', err));
}

/** Runs `open` with the orchestrator this window holds, so Go moves it into the review window; the
 * terminal stays here when the move is refused or fails. */
export async function sendAgent(
  sessions: readonly Session[],
  taskId: string,
  open: (agent?: ReviewAgentMove) => Promise<OpenReviewWindowResult>,
): Promise<OpenReviewWindowResult> {
  const store = useTerminalsStore();
  const session = runningOrchestrator(sessions, taskId);
  if (!session || !store.terminalSession(session.terminalId)) return open();
  const id = session.terminalId;
  let prepared: Awaited<ReturnType<typeof store.prepareTerminalMove>>;
  try {
    prepared = await store.prepareTerminalMove(id, { maxBytes: MAX_SNAPSHOT_BYTES });
  } catch (err) {
    logError('review', 'agent move failed', err);
    return open();
  }
  if (!prepared.live) return open();
  let result: OpenReviewWindowResult;
  try {
    result = await open({ sessionId: session.id, terminalId: id, terminal: prepared.payload });
  } catch (err) {
    await release(id);
    throw err;
  }
  if (result.agentMoved) store.detachTerminalSession(id);
  else await release(id);
  return result;
}

/** Adopts every terminal Go hands this window: boot pull plus doorbell, one pull at a time. */
export function installAgentArrivals(): void {
  const store = useTerminalsStore();
  let pulling: Promise<void> = Promise.resolve();

  // Every push rings the doorbell, so one take per pull drains the inbox.
  async function pullOnce(): Promise<void> {
    const a = await control.adeTaskReviewAgentTake();
    if (a)
      await store.adoptTerminalSession(agentTab(a.terminalId, a.cwd), a.terminal ?? NO_SNAPSHOT);
  }

  function pull(): void {
    pulling = pulling
      .then(pullOnce)
      .catch((err: unknown) => logError('review', 'agent arrival failed', err));
  }

  control.onAdeTaskReviewAgent(pull);
  pull();
}

/** Review window: before the close completes, hands the agent terminal this window shows back to
 * the window it came from, screen included. */
export function useAgentReturn(terminalId: () => string): void {
  const store = useTerminalsStore();
  const stop = control.beforeWindowFlushed(async () => {
    const id = terminalId();
    if (!id || !store.terminalSession(id)) return;
    try {
      const prepared = await store.prepareTerminalMove(id, { maxBytes: MAX_SNAPSHOT_BYTES });
      if (!prepared.live) return;
      try {
        await control.adeTaskReturnReviewAgent({ terminalId: id, terminal: prepared.payload });
        store.detachTerminalSession(id);
      } catch (err) {
        await release(id);
        throw err;
      }
    } catch (err) {
      logError('review', 'agent return failed', err);
    }
  });
  onScopeDispose(stop);
}
