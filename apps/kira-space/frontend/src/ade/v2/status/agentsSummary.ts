import { type ActivityKind, activityKind, countKinds } from '../activity';
import type { Session } from '../wire';

export interface AgentsSummary {
  total: number;
  /** Kinds present among running sessions, most urgent first. */
  rows: { kind: ActivityKind; count: number }[];
  input: number;
  /** The most urgent kind present; `idle` when none run. */
  top: ActivityKind;
}

/** Counts running sessions by activity, the same kinds the All sessions page shows. */
export function agentsSummary(sessions: readonly Session[]): AgentsSummary {
  const rows = countKinds(sessions.filter((s) => s.state === 'running').map(activityKind));
  return {
    total: rows.reduce((n, r) => n + r.count, 0),
    rows,
    input: rows.find((r) => r.kind === 'input')?.count ?? 0,
    top: rows[0]?.kind ?? 'idle',
  };
}
