import { t } from '@theme/i18n';
import { compareNatural } from '@workbench/behaviour/match';
import { type ActivityKind, activityKind, agentSessionName, shortId } from '../activity';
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
  /** Strip tab name: `Implement · repo`, or `Review agent`. */
  tabName: string;
  shortId: string;
}

export function sessionView(s: Session, look: SessionLookup): SessionView {
  const task = look.task(s.taskId);
  const branch = s.branchId ? look.branch(s.branchId) : undefined;
  const repo = branch ? look.repoLabel(branch.codeRepoId) : '';
  const branchName = branch?.name ?? '';
  const stepName = s.stepId;
  const specLabel = t('space.ade.needs.scope.spec.label');
  const id = shortId(s.id);
  const review = s.purpose === 'review';
  const named = (...parts: string[]): string => parts.filter(Boolean).join(' · ');
  const reviewLabel = t('space.ade.review.agent.label');
  const resumed = (name: string): string =>
    s.resumes ? t('space.ade.sessionList.resumed.label', { name }) : name;
  const tabName = review
    ? reviewLabel
    : resumed(named(stepName || agentSessionName(id), repo || specLabel));
  return {
    session: s,
    kind: activityKind(s),
    repo,
    branch: branchName,
    hostId: task?.hostId ?? '',
    tabName,
    shortId: id,
  };
}

/** The instant a session row reads as its age: its last said line, else its last activity. */
export function sessionAgoAt(s: Session): number {
  return s.lastMessageAt || s.lastActiveAt;
}

export function byRecent(a: Session, b: Session): number {
  return b.lastActiveAt - a.lastActiveAt || compareNatural(a.id, b.id);
}

/** Reuses the cached view when every derived field is unchanged, so rows keep props across board
 * pushes. */
export function reuseView(cache: WeakMap<Session, SessionView>, fresh: SessionView): SessionView {
  const prev = cache.get(fresh.session);
  if (
    prev &&
    (Object.keys(fresh) as (keyof SessionView)[]).every((k) => Object.is(prev[k], fresh[k]))
  )
    return prev;
  cache.set(fresh.session, fresh);
  return fresh;
}
