import { canonicalPath } from '@shared/domain/path';
import type { TerminalLaunch } from '@workbench/automations/module';
import { useTabsStore } from './tabs';
import type { WorkspaceKey } from './workspace';

export type { TerminalLaunch };

export interface OpenTerminalTabOpts {
  workspaceId: WorkspaceKey;
  cwd: string;
  codeRepoId?: string;
  launch?: TerminalLaunch;
  /** Id of a tab the new one replaces in place. */
  replace?: string;
}

// Opens a terminal tab in `opts.workspaceId` — in practice always a repo id (state/repoTabs.ts's
// openRepoTerminalTab) or GENERAL_WORKSPACE. `useTabsStore` is called inside the body, not at
// module load: tabs.ts -> tabKinds -> coderepos -> workspace -> repoTabs -> here is an import
// cycle, so the store may still be uninitialised when this module evaluates.
export function openTerminalTab(opts: OpenTerminalTabOpts): { id: string; reused: boolean } {
  return useTabsStore().openTab(
    'terminal',
    null,
    opts.cwd,
    () => ({
      cwd: canonicalPath(opts.cwd),
      codeRepoId: opts.codeRepoId ?? '',
      command: opts.launch?.command ?? '',
      label: opts.launch?.label ?? '',
      color: opts.launch?.color ?? 'none',
      launchKind: opts.launch?.kind ?? 'shell',
      scriptId: opts.launch?.scriptId ?? '',
      launchToken: opts.launch?.launchToken ?? '',
      taskId: opts.launch?.taskId ?? '',
      branchId: opts.launch?.branchId ?? '',
    }),
    { reuse: false, workspaceId: opts.workspaceId, replace: opts.replace },
  );
}
