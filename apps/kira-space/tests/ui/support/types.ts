export interface ControlSnapshot<T = unknown> {
  /** A value from tests/ui/support/ipcChannels.ts's IPC map. */
  channel: string;
  /**
   * Exactly what the renderer sends; matches a request to a snapshot when a channel has several.
   */
  args?: unknown;
  response?: T;
  error?: { code: string; message: string; details?: unknown };
  hold?: boolean;
}
