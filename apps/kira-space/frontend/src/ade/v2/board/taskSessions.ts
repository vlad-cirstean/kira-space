import type { MessageKey } from '@theme/i18n';
import { activityKind } from '../activity';
import type { Session, Task } from '../wire';

export type TaskSessionState = 'input' | 'running' | 'unseen' | 'open' | 'none';

/** Indicator tooltip per state; `{count}` is working agents for running, else open agents. */
export const TASK_SESSIONS_TIP = {
  input: 'space.ade.plan.card.sessionsInput.tooltip',
  running: 'space.ade.plan.card.sessionsRunning.tooltip',
  unseen: 'space.ade.plan.card.sessionsUnseen.tooltip',
  open: 'space.ade.plan.card.sessionsOpen.tooltip',
  none: 'space.ade.plan.card.sessionsNone.tooltip',
} as const satisfies Record<TaskSessionState, MessageKey>;

/** What the indicator speaks for: a task's or one branch's sessions. */
export interface TaskSessions {
  state: TaskSessionState;
  /** Working agents in the running state, else open (live) agents. */
  count: number;
}

/** Empty grey circle: no agent open. Check: an agent is open, none running. Input, running and
 * unseen win in that order. Review sessions belong to the review agent and never count; a review
 * task has no indicator. */
export function taskSessionsOf(
  task: Pick<Task, 'kind'>,
  sessions: readonly Session[],
): TaskSessions | null {
  if (task.kind === 'review') return null;
  const own = sessions.filter((s) => s.purpose !== 'review');
  const live = own.filter((s) => s.state === 'running');
  const working = live.filter((s) => {
    const kind = activityKind(s);
    return kind === 'working' || kind === 'waiting';
  });
  let state: TaskSessionState = 'none';
  if (live.some((s) => activityKind(s) === 'input')) state = 'input';
  else if (working.length > 0) state = 'running';
  else if (own.some((s) => activityKind(s) === 'unseen')) state = 'unseen';
  else if (live.length > 0) state = 'open';
  return { state, count: state === 'running' ? working.length : live.length };
}

/** The own session that spoke last: newest `lastMessageAt` with text, ties by recent activity;
 * null when none has. */
export function lastSaidOf(sessions: readonly Session[]): Session | null {
  return sessions
    .filter((s) => s.purpose !== 'review' && s.lastMessage)
    .reduce<Session | null>((a, b) => {
      if (!a) return b;
      const d = (b.lastMessageAt ?? 0) - (a.lastMessageAt ?? 0);
      return d > 0 || (d === 0 && b.lastActiveAt > a.lastActiveAt) ? b : a;
    }, null);
}

/** The session a click on the indicator opens: the one that set its state (input, else most recent
 * working, else most recent unseen, else most recent live); `''` when none. */
export function leadSessionOf(sessions: readonly Session[]): string {
  const own = sessions.filter((s) => s.purpose !== 'review');
  const live = own.filter((s) => s.state === 'running');
  const recent = (list: readonly Session[]): string =>
    list.reduce<Session | null>((a, b) => (a && a.lastActiveAt >= b.lastActiveAt ? a : b), null)
      ?.id ?? '';
  const input = live.filter((s) => activityKind(s) === 'input');
  if (input.length > 0) return recent(input);
  const working = live.filter((s) => {
    const kind = activityKind(s);
    return kind === 'working' || kind === 'waiting';
  });
  if (working.length > 0) return recent(working);
  const unseen = own.filter((s) => activityKind(s) === 'unseen');
  if (unseen.length > 0) return recent(unseen);
  return recent(live);
}
