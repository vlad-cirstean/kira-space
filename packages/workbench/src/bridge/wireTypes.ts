// Wire shapes package files consume, restated here because a package cannot import the app's
// generated `@bindings/*` output.

/** The screen and process state of a Runs terminal tab that moves with it. */
export interface TabTerminalPayload {
  snapshot: string;
  cols: number;
  rows: number;
  status: 'running' | 'exited' | 'failed';
  exitCode?: number;
  error?: string;
  shell: string;
}

/** What `HoldResult` of `terminalHold` carries. */
export interface TerminalHold {
  end: number;
  live: boolean;
}

/** What `terminalAdopt` returns: the output held while the terminal moved. */
export interface TerminalAdopt {
  data: string;
  end: number;
  truncated: boolean;
  exited: boolean;
  exitCode?: number;
  error?: string;
}

/** The bound KeepAwakeService status. */
export interface KeepAwakeStatus {
  manual: boolean;
  supported: boolean;
  error: string;
}

/** The bound UpdateService.Status result. */
export interface AppUpdateStatus {
  updateAvailable: boolean;
  currentVersion: string;
  targetVersion: string;
  newestVersion: string;
  installLogPath: string;
}
