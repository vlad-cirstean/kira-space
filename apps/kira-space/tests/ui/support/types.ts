export interface ControlSnapshot<T = unknown> {
  /** A value from tests/ui/support/ipcChannels.ts's IPC map. */
  channel: string;
  /** Exactly what the renderer sends; matches a request to a snapshot when a channel has several. Optional: JSON.stringify drops
   *  an `undefined` args key from the committed fixture. */
  args?: unknown;
  /** Optional: a channel resolving `void` captures `response: undefined`, which JSON.stringify drops. */
  response?: T;
  /** When set, mockRuntime.ts answers this snapshot as a failed bound call; control.ts `unwrap` reads `.cause.code`/`.cause.message`. Excludes `response`. */
  error?: { code: string; message: string; details?: unknown };
  /** Holds this call's reply until the spec calls the handle's `release()` for the channel (ControlMockHandle). */
  hold?: boolean;
}
