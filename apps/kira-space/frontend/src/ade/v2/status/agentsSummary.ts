import { compareNatural } from '@workbench/behaviour/match';
import { type ActivityKind, activityKind, countKinds } from '../activity';
import type { Session } from '../wire';

export interface AgentsSummary {
  total: number;
  /** Kinds present among running sessions, most urgent first. */
  rows: { kind: ActivityKind; count: number }[];
  input: number;
  /** The most urgent kind present; `idle` when none run. */
  top: ActivityKind;
  /** Of the `top` kind, the session waiting longest; `null` when none run. */
  topSession: Session | null;
}

/** Counts running sessions by activity, most urgent kind first. */
export function agentsSummary(sessions: readonly Session[]): AgentsSummary {
  const running = sessions.filter((s) => s.state === 'running');
  const rows = countKinds(running.map(activityKind));
  const top = rows[0]?.kind ?? 'idle';
  const topSession =
    running
      .filter((s) => activityKind(s) === top)
      .sort((a, b) => a.lastActiveAt - b.lastActiveAt || compareNatural(a.id, b.id))[0] ?? null;
  return {
    total: running.length,
    rows,
    input: rows.find((r) => r.kind === 'input')?.count ?? 0,
    top,
    topSession,
  };
}
