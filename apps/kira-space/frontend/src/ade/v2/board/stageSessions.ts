import type { Session } from '../wire';

const REVIEW = 'review';

/** Running terminal sessions a move leaves behind: another step's, plus the review agent when
 * leaving review. Mirrors Go `stageSessions`. */
export function stageSessions(
  sessions: readonly Session[],
  taskId: string,
  from: string,
  to: string,
): Session[] {
  return sessions.filter((s) => {
    if (s.taskId !== taskId || s.mode !== 'tui' || s.state !== 'running') return false;
    if (s.purpose === REVIEW) return from === REVIEW && to !== REVIEW;
    return s.stepId !== '' && s.stepId !== to;
  });
}
