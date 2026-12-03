import type { TerminalTabState } from '@shared/domain/tabs';
import type { TerminalRendererDeps } from './terminalRenderer';
import type { TerminalMountSession } from './useTerminalMount';

// Split out of TerminalHostView.vue so plain .ts files can import these types: tsgo resolves a
// `.vue` import to env.d.ts's default-export-only shim, where vue-tsc resolves named types.
export type TerminalHostTabState = Pick<
  TerminalTabState,
  'codeRepoId' | 'cwd' | 'command' | 'launchKind'
> & { scriptId?: string; launchToken?: string };

export interface TerminalHostDeps {
  rendererDeps: TerminalRendererDeps;
  terminalSession: (tabId: string) => TerminalMountSession | undefined;
  openTerminalSession: (
    tabId: string,
    codeRepoId: string,
    cwd: string,
    cols: number,
    rows: number,
    command: string,
    launchKind: TerminalHostTabState['launchKind'],
    scriptId: string,
    launchToken: string,
  ) => Promise<void>;
  resizeTerminal: (tabId: string, cols: number, rows: number) => void;
}
