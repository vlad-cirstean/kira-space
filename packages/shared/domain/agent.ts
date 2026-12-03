import { z } from 'zod';

// terminal.AgentSession's own wire projection (bridge/terminal.go's AgentSessionWire) — one live
// Claude Code tab, across every window (§11: the count's authority is Go).
export interface AgentSession {
  terminalId: string;
  cwd: string;
}

// ChannelAgentSessions' own payload (bridge/terminal.go's AgentSessionsEvent) — a list, not a bare
// count: a bare count would leave the status-bar tooltip unable to say *which* sessions.
export interface AgentSessionsEvent {
  sessions: AgentSession[];
}

// Every field the listener kept; everything else (tool_input, tool_response, transcript_path, ...)
// was already dropped server-side and never reaches here.
export interface AgentEvent {
  terminalId: string;
  event: string;
  sessionId: string;
  cwd: string;
  toolName: string;
  toolUseId: string;
  notificationType: string;
  message: string; // bounded server-side (§6.1)
  source: string; // SessionStart
  reason: string; // SessionEnd
  lastAssistantMessage: string; // Stop, bounded server-side
  agentId: string; // set when a subagent fired the event; '' for the main session
  background: number; // live background task count, set on Stop and SubagentStop, else 0
}

// Reducer output — one Claude Code tab's current activity, derived from the AgentEvent stream by
// state/agentActivity.ts's reduceAgentActivity.
export type AgentPhase = 'idle' | 'working' | 'attention' | 'waiting';

export interface AgentActivity {
  phase: AgentPhase;
  runningTools: string[]; // tool_use_id, insertion-ordered, capped at MAX_RUNNING_TOOLS
  toolName: string | null; // most recent PreToolUse's tool, for the tooltip
  message: string | null; // Notification text, when phase is 'attention'
  sessionId: string | null;
  // Turns 'idle' into 'waiting' on Stop.
  wakeArmed: boolean;
  // at is P129 Part 1's own addition: receipt time (ms) of the event that produced this activity —
  // every event updates it, including one that leaves phase unchanged.
  at: number;
  // Live background task count from the last Stop (or SubagentStop).
  background: number;
}

// agentsvc.Info: what the UI needs to name and configure one agent provider.
export const agentInfoSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  label: z.string(),
  productLabel: z.string(),
  command: z.string(),
  headlessLabel: z.string(),
  models: z.array(z.object({ id: z.string(), label: z.string() })),
  defaultModel: z.string(),
  hooks: z.boolean(),
  usage: z.boolean(),
});
export type AgentInfo = z.infer<typeof agentInfoSchema>;

// agentsvc.Entry: one registered provider and whether its CLI is installed.
export const agentEntrySchema = /*#__PURE__*/ agentInfoSchema.extend({ available: z.boolean() });
export type AgentEntry = z.infer<typeof agentEntrySchema>;
