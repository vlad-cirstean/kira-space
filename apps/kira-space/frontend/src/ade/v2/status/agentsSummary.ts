import { ACTIVITY_RANK, type ActivityKind, activityKind } from '../activity';
import type { Session } from '../wire';

export type RunningKind = Exclude<ActivityKind, 'unseen' | 'stopped'>;

export interface AgentsSummary {
  total: number;
  byKind: Record<RunningKind, number>;
  /** The most urgent kind present; `idle` when none run. */
  top: RunningKind;
}

/** Counts running sessions by activity. */
export function agentsSummary(sessions: readonly Session[]): AgentsSummary {
  const byKind: Record<RunningKind, number> = { input: 0, working: 0, waiting: 0, idle: 0 };
  let total = 0;
  for (const s of sessions) {
    if (s.state !== 'running') continue;
    // A running session flagged unseen is idle for this count.
    const raw = activityKind(s);
    const kind: RunningKind = raw === 'unseen' || raw === 'stopped' ? 'idle' : raw;
    total++;
    byKind[kind]++;
  }
  const top = (Object.keys(byKind) as RunningKind[])
    .filter((k) => byKind[k] > 0)
    .sort((a, b) => ACTIVITY_RANK[a] - ACTIVITY_RANK[b])[0];
  return { total, byKind, top: top ?? 'idle' };
}
