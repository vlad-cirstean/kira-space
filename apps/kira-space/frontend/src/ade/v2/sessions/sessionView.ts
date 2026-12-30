import { t } from '@theme/i18n';
import { compareNatural } from '@workbench/behaviour/match';
import { type ActivityKind, activityKind } from '../activity';
import type { Branch, Session, Task } from '../wire';

// A session as the Sessions tab shows it. Pure: an archived task's session
// degrades to its ids instead of failing.

type LookupBranch = Pick<Branch, 'name' | 'codeRepoId'>;

export interface SessionLookup {
  task: (id: string) => Task | undefined;
  branch: (id: string) => LookupBranch | undefined;
  repoLabel: (codeRepoId: string) => string;
}

export interface SessionView {
  session: Session;
  kind: ActivityKind;
  /** Repo nickname; `''` for a task-level (spec) session. */
  repo: string;
  /** Branch name; `''` for a task-level session. */
  branch: string;
  /** The task's Docker host; '' runs on this computer. */
  hostId: string;
  /** The session's short name: `reviewer`, `Orchestrator`, `reviewer 2`. */
  tabName: string;
  /** Codicon of the agent that ran it. */
  agentIcon: string;
}

export interface SessionTitle {
  /** A spawned agent's own name; null is the orchestrator. */
  name: string | null;
  /** From 2, when an earlier running session of the task has the same name. */
  nth: number | null;
}

/** The session's title among `all` sessions. Only running ones are numbered, by start then id. */
export function sessionTitle(s: Session, all: readonly Session[]): SessionTitle {
  const name = s.name || null;
  const earlier = (o: Session): boolean =>
    o.startedAt < s.startedAt || (o.startedAt === s.startedAt && o.id < s.id);
  const nth =
    s.state === 'running'
      ? 1 +
        all.filter(
          (o) =>
            o.taskId === s.taskId &&
            o.state === 'running' &&
            (o.name || null) === name &&
            earlier(o),
        ).length
      : 1;
  return { name, nth: nth > 1 ? nth : null };
}

/** Codicons has no OpenCode mark, so it and any unknown provider read as a robot. */
export const agentIcon = (provider: string): string => (provider === 'claude' ? 'claude' : 'robot');

export function sessionView(s: Session, look: SessionLookup, all: readonly Session[]): SessionView {
  const task = look.task(s.taskId);
  const branch = s.branchId ? look.branch(s.branchId) : undefined;
  const repo = branch ? look.repoLabel(branch.codeRepoId) : '';
  const branchName = branch?.name ?? '';
  const title = sessionTitle(s, all);
  const name = title.name ?? t('space.ade.orchestrator.badge.label');
  return {
    session: s,
    kind: activityKind(s),
    repo,
    branch: branchName,
    hostId: task?.hostId ?? '',
    tabName: title.nth ? `${name} ${title.nth}` : name,
    agentIcon: agentIcon(s.provider),
  };
}

/** The instant a session row reads as its age: its last said line, else its last activity. */
export function sessionAgoAt(s: Session): number {
  return s.lastMessageAt || s.lastActiveAt;
}

export function byRecent(a: Session, b: Session): number {
  return b.lastActiveAt - a.lastActiveAt || compareNatural(a.id, b.id);
}
