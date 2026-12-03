import type { AgentActivity, AgentEvent } from '@shared/domain/agent';

export const MAX_RUNNING_TOOLS = 64;

// A PreToolUse naming one arms `wakeArmed`, so a following Stop reads 'waiting'. A background
// `Bash` run cannot: `tool_input` is never decoded (privacy).
const WAKE_TOOLS = new Set(['Monitor', 'ScheduleWakeup']);

function emptyActivity(sessionId: string | null, now: number): AgentActivity {
  return {
    phase: 'idle',
    runningTools: [],
    toolName: null,
    message: null,
    sessionId,
    wakeArmed: false,
    at: now,
    background: 0,
  };
}

function reduceNotification(base: AgentActivity, event: AgentEvent, now: number): AgentActivity {
  // An idle session is not "needs input": phase stays put and message is not overwritten.
  if (event.notificationType === 'idle_prompt' || event.notificationType === 'auth_success') {
    return { ...base, at: now };
  }
  // Does not clear runningTools: a permission prompt arrives during a tool call.
  return { ...base, phase: 'attention', message: event.message || null, at: now };
}

// Each hook is its own `curl` process, so a PostToolUse can arrive before its PreToolUse. Pure:
// `now` is injected.
export function reduceAgentActivity(
  prev: AgentActivity | undefined,
  event: AgentEvent,
  now: number,
): AgentActivity {
  const base = prev ?? emptyActivity(event.sessionId || null, now);
  if (event.agentId !== '') {
    // A subagent moves the main phase only for what needs the user: a non-idle Notification enters
    // 'attention', PostToolUse leaves it.
    if (event.event === 'SubagentStop') return { ...base, background: event.background, at: now };
    if (event.event === 'Notification') return reduceNotification(base, event, now);
    if (event.event === 'PostToolUse' && base.phase === 'attention') {
      return { ...base, phase: 'working', at: now };
    }
    return { ...base, at: now };
  }
  switch (event.event) {
    case 'SessionStart':
      // Resets, not merges: rerunning `claude` in the same tab starts clean.
      return emptyActivity(event.sessionId || null, now);
    case 'UserPromptSubmit':
      // The one reliable "working" start for a text-only reply; it always ends the previous turn's
      // wake arming.
      return { ...base, phase: 'working', message: null, wakeArmed: false, at: now };
    case 'PreToolUse': {
      const runningTools = base.runningTools.includes(event.toolUseId)
        ? base.runningTools
        : [...base.runningTools, event.toolUseId].slice(-MAX_RUNNING_TOOLS);
      const wakeArmed = base.wakeArmed || WAKE_TOOLS.has(event.toolName);
      return {
        ...base,
        phase: 'working',
        runningTools,
        toolName: event.toolName,
        wakeArmed,
        at: now,
      };
    }
    case 'PostToolUse': {
      // Pairing is by tool_use_id, never a depth counter: a counter would go negative and strand
      // the phase. An unmatched id is a no-op.
      const runningTools = base.runningTools.filter((id) => id !== event.toolUseId);
      // The prompt that caused 'attention' was answered.
      const phase = base.phase === 'attention' ? 'working' : base.phase;
      return { ...base, phase, runningTools, at: now };
    }
    case 'Notification':
      return reduceNotification(base, event, now);
    case 'Stop': {
      // `wakeArmed` is the one signal the session expects an external event, not the user.
      const phase = base.wakeArmed ? 'waiting' : 'idle';
      // Clearing everything else heals a session that lost a PostToolUse to the listener's bounds
      // (internal/harness/claude/hooks/http.go).
      return {
        ...base,
        phase,
        runningTools: [],
        toolName: null,
        message: null,
        wakeArmed: false,
        background: event.background,
        at: now,
      };
    }
    case 'SessionEnd':
      return { ...base, background: 0, at: now };
    default:
      return { ...base, at: now };
  }
}
