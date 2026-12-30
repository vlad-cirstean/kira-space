import type { AgentActivity } from '@shared/domain/agent';
import { idBody, isUuid } from '@shared/ids';
import { type MessageKey, messageDefaults, t } from '@theme/i18n';
import type { Session } from './wire';

export type ActivityKind = 'input' | 'unseen' | 'working' | 'waiting' | 'idle' | 'stopped';

const ACTIVITY_KEY = {
  input: 'space.ade.activity.input.status',
  unseen: 'space.ade.activity.unseen.status',
  working: 'space.ade.activity.working.status',
  waiting: 'space.ade.activity.waiting.status',
  idle: 'common.state.idle.status',
  stopped: 'space.ade.activity.stopped.status',
} as const satisfies Record<ActivityKind, MessageKey>;

export const activityLabel = (kind: ActivityKind): string => t(ACTIVITY_KEY[kind]);

/** `Claude 9ab0`: the agent's name and a short session id. */
export const agentSessionName = (shortSessionId: string): string =>
  `${messageDefaults().agent} ${shortSessionId}`;

/** Last four characters of a UUID (a v7 head is a timestamp), else the first four of a prefixed
 * id's body. */
export function shortId(id: string): string {
  return isUuid(id) ? id.slice(-4) : idBody(id).slice(0, 4);
}

const PHASE: Record<AgentActivity['phase'], Session['activity']> = {
  attention: 'input',
  working: 'working',
  waiting: 'waiting',
  idle: 'idle',
};

/** TUI activity comes from the agent-hook store, not the server: no hook reads `idle`, idle with
 * background tasks `working`, an armed wake `waiting`. `at` is the live receipt time; the wire
 * `lastActiveAt` flushes only at turn end. */
export function withTuiActivity(
  sessions: readonly Session[],
  activity: ReadonlyMap<string, Pick<AgentActivity, 'phase' | 'background'> & { at?: number }>,
): Session[] {
  return sessions.map((s) => {
    if (s.mode !== 'tui' || s.state !== 'running') return s;
    const entry = activity.get(s.terminalId);
    const phase = entry ? PHASE[entry.phase] : 'idle';
    const background = entry ? entry.background : s.background;
    return {
      ...s,
      activity: phase === 'idle' && background > 0 ? 'working' : phase,
      lastActiveAt: entry?.at ? Math.max(s.lastActiveAt, entry.at) : s.lastActiveAt,
    };
  });
}

/** A tool call held for approval reads `working` to the agent's hooks; its session asks for the
 * user. */
export function withHeld(sessions: readonly Session[], held: ReadonlySet<string>): Session[] {
  return sessions.map((s) =>
    s.state === 'running' && held.has(s.id) ? { ...s, activity: 'input' } : s,
  );
}

/** Display precedence: a busy running session shows that; else unseen; else idle or stopped. */
export function activityKind(s: Session): ActivityKind {
  if (
    s.state === 'running' &&
    (s.activity === 'input' || s.activity === 'working' || s.activity === 'waiting')
  ) {
    return s.activity;
  }
  if (s.unseen) return 'unseen';
  if (s.state !== 'running') return 'stopped';
  return 'idle';
}
