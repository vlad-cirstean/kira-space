/** The call matcher's contract: it answers a backend call from the spec's snapshots, and a carrier
 * (web routes, or the GPUI host's open calls) delivers the outcome. No Playwright import. */
import type { CanonicalOptions, ControlLogEntry, ControlSnapshot } from '../mockRuntime';

export type { CanonicalOptions, ControlLogEntry, ControlSnapshot };

export interface CallError {
  code: string;
  message: string;
  details?: unknown;
}

/** An answer ready to deliver. `json` is the response already serialized, `'null'` for none. */
export type CallAnswer =
  | { readonly kind: 'value'; readonly json: string }
  | { readonly kind: 'error'; readonly error: CallError };

/** `held` resolves once the spec releases the channel. */
export type CallOutcome =
  | CallAnswer
  | { readonly kind: 'held'; readonly answer: Promise<CallAnswer> };

/** A call no snapshot, responder or default answers; the matcher also returns an `E_FIXTURE_MISS`
 * error for it. */
export interface CallMiss {
  channel: string;
  args: unknown;
}

export interface CallMatcherConfig {
  wildcardDefaults: Readonly<Record<string, string>>;
  canonicalOptions: CanonicalOptions;
  /** Called with the live args when the direct lookup finds no snapshot; `findSnap` re-runs the
   * lookup against rewritten args. */
  resolveSnapshotFallback?: (
    channel: string,
    args: unknown,
    findSnap: (args: unknown) => ControlSnapshot | undefined,
  ) => ControlSnapshot | undefined;
  /** Called when no snapshot answers, before `wildcardDefaults`; returns the JSON response, or
   * undefined to fall through. */
  resolveMissingBody?: (
    channel: string,
    byChannel: ReadonlyMap<string, readonly ControlSnapshot[]>,
    args: unknown,
  ) => string | undefined;
}

export interface CallMatcher {
  /** Logs the call and picks its answer. `channel` is the legacy channel string. */
  call(channel: string, args: unknown): CallOutcome;
  /** The carrier delivered this answer to the app: runs the `onAnswered` listeners. */
  delivered(channel: string, args: unknown, answer: CallAnswer): Promise<void>;
  onAnswered(
    listener: (channel: string, args: unknown, answer: CallAnswer) => void | Promise<void>,
  ): void;
  /** Releases one held call on `channel`; banked if it has not arrived. */
  release(channel: string): void;
  /** From now on answers every call on `channel` with `response`. */
  respond(channel: string, response: unknown): void;
  log(): ControlLogEntry[];
  misses(): CallMiss[];
}
