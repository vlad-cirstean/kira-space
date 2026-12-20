import type { TabTerminalPayload } from '@workbench/bridge/wireTypes';
import type { AdoptedTerminalTab } from '@workbench/state/createTerminalsStore';

/** The terminal tab an agent session shows in a pane: no repo, no command, an agent launch. */
export function agentTab(terminalId: string, cwd: string): AdoptedTerminalTab {
  return { tabId: terminalId, codeRepoId: '', cwd, command: '', launchKind: 'agent' };
}

/** A terminal adopted without a screen to restore: the held output replays on a blank one. */
export const NO_SNAPSHOT: TabTerminalPayload = {
  snapshot: '',
  cols: 100,
  rows: 30,
  status: 'running',
  shell: '',
};
