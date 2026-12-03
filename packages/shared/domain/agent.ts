import { z } from 'zod';

export interface AgentSession {
  terminalId: string;
  cwd: string;
}

export interface AgentSessionsEvent {
  sessions: AgentSession[];
}

export interface AgentEvent {
  terminalId: string;
  event: string;
  sessionId: string;
  cwd: string;
  toolName: string;
  toolUseId: string;
  notificationType: string;
  message: string; // bounded server-side
  source: string; // SessionStart
  reason: string; // SessionEnd
  lastAssistantMessage: string; // Stop, bounded server-side
  agentId: string;
  background: number;
}

// One Claude Code tab's current activity, reduced from the AgentEvent stream (reduceAgentActivity).
export type AgentPhase = 'idle' | 'working' | 'attention' | 'waiting';

export interface AgentActivity {
  phase: AgentPhase;
  runningTools: string[]; // tool_use_id, insertion-ordered, capped at MAX_RUNNING_TOOLS
  toolName: string | null; // most recent PreToolUse's tool, for the tooltip
  message: string | null; // Notification text, when phase is 'attention'
  sessionId: string | null;
  // Turns 'idle' into 'waiting' on Stop.
  wakeArmed: boolean;
  // Receipt time (ms) of the latest event, including one that leaves phase unchanged.
  at: number;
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
