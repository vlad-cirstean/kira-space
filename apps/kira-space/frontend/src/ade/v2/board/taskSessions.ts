import type { MessageKey } from '@theme/i18n';
import { type ActivityKind, activityKind } from '../activity';
import type { Session } from '../wire';

type TaskSessionState = 'input' | 'running' | 'unseen' | 'idle' | 'finished';

/** Indicator tooltip per state; `{count}` is the running sessions. */
export const TASK_SESSIONS_TIP = {
  input: 'space.ade.plan.card.sessionsInput.tooltip',
  running: 'space.ade.plan.card.sessionsRunning.tooltip',
  unseen: 'space.ade.plan.card.sessionsUnseen.tooltip',
  idle: 'space.ade.plan.card.sessionsIdle.tooltip',
  finished: 'space.ade.plan.card.sessionsFinished.tooltip',
} as const satisfies Record<TaskSessionState, MessageKey>;

/** Indicator glyph per state; `finished` has none (a check mark). */
export const TASK_SESSIONS_GLYPH = {
  input: 'input',
  running: 'working',
  unseen: 'unseen',
  idle: 'idle',
  finished: null,
} as const satisfies Record<TaskSessionState, ActivityKind | null>;

export interface TaskSessions {
  state: TaskSessionState;
  running: number;
}

/** Review sessions belong to the review agent and never count. `idle`: some session runs and none
 * works; `finished`: every session stopped. */
export function taskSessionsOf(sessions: readonly Session[]): TaskSessions | null {
  const own = sessions.filter((s) => s.purpose !== 'review');
  if (own.length === 0) return null;
  const live = own.filter((s) => s.state === 'running');
  let state: TaskSessionState = 'finished';
  if (live.some((s) => activityKind(s) === 'input')) state = 'input';
  else if (
    live.some((s) => {
      const kind = activityKind(s);
      return kind === 'working' || kind === 'waiting';
    })
  )
    state = 'running';
  else if (own.some((s) => activityKind(s) === 'unseen')) state = 'unseen';
  else if (live.length > 0) state = 'idle';
  return { state, running: live.length };
}
