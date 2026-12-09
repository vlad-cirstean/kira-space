import type { TerminalTabState } from '@shared/domain/tabs';
import type { TerminalRendererDeps } from './terminalRenderer';
import type { TerminalMountSession } from './useTerminalMount';

// Split from TerminalHostView.vue so .ts files can import these types: tsgo resolves `.vue` to a
// default-export-only shim.
export type TerminalHostTabState = Pick<
  TerminalTabState,
  'codeRepoId' | 'cwd' | 'command' | 'launchKind'
> & { scriptId?: string; launchToken?: string; prepared?: string };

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
