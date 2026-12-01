import { z } from 'zod';

// The exec CLIs Settings lists. Type only: the bridge trusts the wire shape, like every sibling method.
const execToolSchema = z.object({
  binary: z.string(),
  label: z.string(),
  builtin: z.boolean(),
  setup: z.object({
    docsUrl: z.string(),
    steps: z.array(
      z.object({ purpose: z.string(), command: z.string(), os: z.string().optional() }),
    ),
  }),
  status: z.object({
    kind: z.string(),
    path: z.string().optional(),
    version: z.string().optional(),
    reason: z.string().optional(),
  }),
  verbs: z.array(z.string()),
  target: z.string(),
  effects: z.array(z.string()),
  defaults: z.object({ read: z.string(), write: z.string(), destructive: z.string() }),
});
const execToolsResultSchema = z.object({ tools: z.array(execToolSchema) });
export type ExecTool = z.infer<typeof execToolSchema>;
export type ExecToolsResult = z.infer<typeof execToolsResultSchema>;
