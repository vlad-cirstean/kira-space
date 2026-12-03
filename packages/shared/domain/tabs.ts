import { z } from 'zod';
import { paletteColorSchema } from './color';
import type { AppMode } from './mode';
import { pathTail } from './tree';

// C5 D2/§4.1: TAB_KIND_MODE's value type widens from AppMode to TabScope — 'repo' is a sentinel
// meaning "this kind's workspace comes from the record's own workspaceId, never from the kind".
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
  path: z.string(), // encoded NodePath, '' for a connection-scoped tab
  order: z.number().int(),
  active: z.boolean(),
  // C5 D2/§4.2: null for every studio/api tab (workspaceKeyOf's own `??` fallback derives the
  // workspace from `kind` instead); the bare repo id (or GENERAL_WORKSPACE) for a repo-scoped tab.
  workspaceId: z.string().nullable().default(null),
};

// Decided once at launch time by the caller (TabStrip.vue's producers), never inferred from
// `command`.
export const terminalLaunchKindSchema = /*#__PURE__*/ z.enum(['shell', 'agent', 'script']);
export type TerminalLaunchKind = z.infer<typeof terminalLaunchKindSchema>;

// Minimal on purpose — a terminal tab's whole content is a live process (never persisted), so state
// carries only what the tab's own title and dropResources path need without a second lookup: cwd
// (the pty's own directory) and codeRepoId (which workspace this terminal belongs to).
export const terminalTabStateSchema = z.object({
  cwd: z.string(),
  codeRepoId: z.string(),
  // The command the shell runs at startup ($SHELL -l -i -c). '' is P83's plain login shell.
  command: z.string().default(''),
  // The tab's own title when set — a script's name, or 'Claude Code'. '' falls back to the cwd's
  // basename, exactly as P83 titled every terminal.
  label: z.string().default(''),
  color: paletteColorSchema.default('none'),
  launchKind: terminalLaunchKindSchema.default('shell'),
  // The stored script a launchKind 'script' tab runs; Go loads its command and folder. '' otherwise.
  scriptId: z.string().default(''),
  // The single-use token a parametrised script's launch carries; never persisted (terminal tabs are not).
  launchToken: z.string().default(''),
  // With `scriptId`, the script tab's run key (the ADE task and branch it runs for).
  taskId: z.string().default(''),
  branchId: z.string().default(''),
});
export type TerminalTabState = z.infer<typeof terminalTabStateSchema>;

// A smart script run's tab: the run it follows and the script's name at open time (the tab title).
// Not persisted, like a terminal tab: the run list reopens it.
export const scriptRunTabStateSchema = /*#__PURE__*/ z.object({
  runId: z.string(),
  label: z.string().default(''),
  // The run key: one tab per script, task and branch.
  scriptId: z.string().default(''),
  taskId: z.string().default(''),
  branchId: z.string().default(''),
});
export type ScriptRunTabState = z.infer<typeof scriptRunTabStateSchema>;

/** 'order_items' — the path tail's name; the connection name is rendered separately. Generic over
 *  any record carrying `kind`/`path`, since `TabRecord` itself lives in the app. */
export function tabTitle(record: { kind: string; path: string }): string {
  const tail = pathTail(record.path);
  // Kira Space never has a 'console' kind, so this branch is inert there, not incorrect.
  if (record.kind === 'console') return tail?.name ?? 'Console';
  return tail?.name ?? record.path;
}
