import { z } from 'zod';

// One popup the Go prompt router routes to a window; metadata only. `target` "" means queued until
// a window opens.
export const promptKindSchema = /*#__PURE__*/ z.enum([
  'schedule',
  'git-credential',
  'mobile-pairing',
  'update',
  'quit',
  'stop-work',
  'handover',
  'masking',
  'approval',
  'prepared',
]);
export type PromptKind = z.infer<typeof promptKindSchema>;

export const routedPromptSchema = /*#__PURE__*/ z.object({
  id: z.string(),
  kind: promptKindSchema,
  ref: z.string(),
  origin: z.string(),
  title: z.string(),
  createdAt: z.number(),
  target: z.string(),
});
export type RoutedPrompt = z.infer<typeof routedPromptSchema>;

// The live work by kind (apps/kira-space/internal/livework.Summary); keepable is what a quit can
// leave running.
export interface RunningWork {
  agents: number;
  runs: number;
  scripts: number;
  other: number;
  keepable: number;
}

// The work a quit would stop (internal/shell.QuitStatus).
export interface QuitStatus extends RunningWork {
  asking: boolean;
  /** Files with unsaved edits across windows; a quit discards them. */
  unsaved: number;
}

// The work on one host: "local" is this computer.
export interface HostWork {
  host: string;
  name: string;
  total: number;
}

export interface WorkSummary extends RunningWork {
  hosts: HostWork[];
}
