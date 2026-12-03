export interface ControlSnapshot<T = unknown> {
  /** A value from tests/ui/support/ipcChannels.ts's IPC map. */
  channel: string;
  /** Exactly what the renderer sends — used by the frontend half to match a request to a
   *  snapshot when a channel has more than one; a channel with exactly one snapshot answers
   *  regardless of its args. Optional because JSON.stringify drops an `undefined`-valued key
   *  entirely, so a channel captured with no args at all has no `args` key in the committed
   *  fixture. */
  args?: unknown;
  /** Optional for the same reason `args` is — a channel that resolves `void` captures
   *  `response: undefined`, which JSON.stringify drops from the committed fixture. */
  response?: T;
  /** When set, mockRuntime.ts answers this snapshot as a failed bound call instead of a 200 —
   *  `control.ts`'s `unwrap` reads `.cause.code`/`.cause.message` off the thrown error. Mutually
   *  exclusive with `response`. */
  error?: { code: string; message: string; details?: unknown };
  /** P129 Part 3 §3.3: holds this call's reply until the spec calls the handle's own `release()`
   *  for this channel (mockRuntime.ts's shared `ControlMockHandle`) — Kira Studio's own
   *  `credential-reveal.spec.ts` precedent, ported for the ade module's own Refresh-pending test. */
  hold?: boolean;
}
