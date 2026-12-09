import { z } from 'zod';
import { paletteColorSchema } from './color';
import type { AppMode } from './mode';
import { pathTail } from './tree';

// 'repo' is a sentinel: the workspace comes from the record's own workspaceId, not the kind.
export type TabScope = AppMode | 'repo';

export { sortSpecSchema } from './queries';

export const pageSizeSchema = /*#__PURE__*/ z.union([
  z.literal(10),
  z.literal(100),
  z.literal(1000),
  z.literal(10000),
]);
export type PageSize = z.infer<typeof pageSizeSchema>;

// Envelope, common to every kind: id/connectionId/path/kind/state/order/active/workspaceId.
export const tabRecordBase = {
  id: z.string(),
  connectionId: z.string().nullable(),
  path: z.string(),
  order: z.number().int(),
  active: z.boolean(),
  // Null for studio/api tabs; the bare repo id (or GENERAL_WORKSPACE) for a repo-scoped tab.
  workspaceId: z.string().nullable().default(null),
};

export const terminalLaunchKindSchema = /*#__PURE__*/ z.enum(['shell', 'agent', 'script']);
export type TerminalLaunchKind = z.infer<typeof terminalLaunchKindSchema>;

// Minimal: a terminal tab's content is a live process, so state carries only cwd and codeRepoId.
export const terminalTabStateSchema = z.object({
  cwd: z.string(),
  codeRepoId: z.string(),
  command: z.string().default(''),
  // The tab's own title when set; '' falls back to the cwd's basename.
  label: z.string().default(''),
  color: paletteColorSchema.default('none'),
  launchKind: terminalLaunchKindSchema.default('shell'),
  scriptId: z.string().default(''),
  // Single-use token of a parametrised script launch; never persisted.
  launchToken: z.string().default(''),
  taskId: z.string().default(''),
  branchId: z.string().default(''),
  // Text an agent prepared (internal/prepared), shown in a bar above the terminal; never typed or
  // run by Kira, and never copied by Duplicate.
  prepared: z.string().default(''),
});
export type TerminalTabState = z.infer<typeof terminalTabStateSchema>;

// A smart script run's tab: the run it follows and the script's name at open; not persisted.
export const scriptRunTabStateSchema = /*#__PURE__*/ z.object({
  runId: z.string(),
  label: z.string().default(''),
  scriptId: z.string().default(''),
  taskId: z.string().default(''),
  branchId: z.string().default(''),
});
export type ScriptRunTabState = z.infer<typeof scriptRunTabStateSchema>;

/** 'order_items': the path tail's name, generic over any record carrying `kind`/`path`. */
export function tabTitle(record: { kind: string; path: string }): string {
  const tail = pathTail(record.path);
  if (record.kind === 'console') return tail?.name ?? 'Console';
  return tail?.name ?? record.path;
}
