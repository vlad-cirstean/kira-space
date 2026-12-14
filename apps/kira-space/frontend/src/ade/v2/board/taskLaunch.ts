import type { MessageKey } from '@theme/i18n';
import type { Branch, Session, Task } from '../wire';

export interface Gate {
  disabled: boolean;
  reason: MessageKey | null;
}

export interface LaunchTarget {
  branchId: string;
  codeRepoId: string;
  repo: string;
  branch: string;
  worktree: string;
  terminal: Gate;
  agent: Gate;
}

const OPEN: Gate = { disabled: false, reason: null };
const off = (reason: MessageKey): Gate => ({ disabled: true, reason });

/** Both need a worktree; the agent also needs setup done, no TUI on the branch and no orchestrator
 * running on another one (a task has one). The terminal stays on during setup. */
export function launchTargets(
  rows: readonly { branch: Branch; repo: string }[],
  sessions: readonly Session[],
  orchestratorOpen: boolean,
): LaunchTarget[] {
  return rows
    .filter((r) => r.branch.name !== '')
    .map(({ branch: b, repo }) => {
      let terminal = OPEN;
      let agent = OPEN;
      if (b.worktree === '') {
        terminal = off('space.ade.taskLaunch.reason.noWorktree.label');
        agent = terminal;
      } else if (b.setup?.state === 'running') {
        agent = off('space.ade.board.setup.running.title');
      } else if (b.setup?.state === 'failed') {
        agent = off('space.ade.needs.kind.setupFailed.label');
      } else if (
        sessions.some((s) => s.mode === 'tui' && s.state === 'running' && s.branchId === b.id)
      ) {
        agent = off('space.ade.taskLaunch.reason.sessionOpen.label');
      } else if (orchestratorOpen) {
        agent = off('space.ade.taskLaunch.reason.orchestratorOpen.label');
      }
      return {
        branchId: b.id,
        codeRepoId: b.codeRepoId,
        repo,
        branch: b.name,
        worktree: b.worktree,
        terminal,
        agent,
      };
    });
}

/** A work task's orchestrator can be started when it never ran or is down. A review task is another
 * owner's PR, worked by review sessions. */
export function orchestratorStartable(task: Pick<Task, 'kind' | 'orchestrator'>): boolean {
  const { state } = task.orchestrator;
  return task.kind !== 'review' && (state === 'none' || state === 'down');
}
