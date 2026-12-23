/** The call matcher: it answers a backend call from the spec's snapshots, and a carrier (web
 * routes, or the GPUI host's open calls) delivers the outcome. No Playwright import. */

/** One control-channel snapshot, structurally the app's `ControlSnapshot`, so a fixture type
 * does not come from a test-infra package. */
export interface ControlSnapshot<T = unknown> {
  channel: string;
  args?: unknown;
  response?: T;
  error?: { code: string; message: string; details?: unknown };
  /** Holds this call's reply until the spec calls `release()`, to stage an ordering race. Never
   * set by a `tests/ipc/**` capture. */
  hold?: boolean;
}

export interface ControlLogEntry {
  channel: string;
  args: unknown;
}

export interface CanonicalOptions {
  /** A key excluded outright: a per-window/tab/terminal id generated at runtime, never
   * reproducible from a committed fixture. */
  excludeKeys: readonly string[];
  /** True drops a key that survived `excludeKeys` and is not `undefined`. */
  dropKey?: (key: string, value: unknown) => boolean;
}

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
    byChannel: ReadonlyMap<string, ControlSnapshot[]>,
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
  /** `log` with each call's arguments in the form snapshots are matched by. */
  trace(): { channel: string; args: string }[];
  /** A call of a method no channel is known for: a miss, though not in `log`. */
  unmapped(method: string, args: unknown): CallAnswer;
  misses(): CallMiss[];
}

// Structured clone keeps a key whose value is `undefined`, JSON drops it: normalise both before
// comparing.
export function canonical(value: unknown, options: CanonicalOptions): string {
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const out: Record<string, unknown> = {};
    for (const key of Object.keys(value as Record<string, unknown>).sort((a, b) =>
      a < b ? -1 : a > b ? 1 : 0,
    )) {
      if (options.excludeKeys.includes(key)) continue;
      const v = (value as Record<string, unknown>)[key];
      if (v === undefined) continue;
      if (options.dropKey?.(key, v)) continue;
      out[key] = v;
    }
    return JSON.stringify(out, (_k, v: unknown) => sortNested(v));
  }
  return JSON.stringify(value, (_k, v: unknown) => sortNested(v));
}

// Nested objects compare by content, not key order (a Go contract writes keys sorted).
function sortNested(v: unknown): unknown {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return v;
  return Object.fromEntries(
    Object.entries(v as Record<string, unknown>).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
  );
}

export const missingSnapshotAnswer = (channel: string, args: unknown): CallAnswer => ({
  kind: 'error',
  error: {
    code: 'E_FIXTURE_MISS',
    message: `no fixture snapshot for ${channel} args ${JSON.stringify(args)}`,
  },
});

const answerOf = (snap: ControlSnapshot): CallAnswer =>
  snap.error
    ? { kind: 'error', error: snap.error }
    : {
        kind: 'value',
        json: snap.response === undefined ? 'null' : JSON.stringify(snap.response),
      };

/** Rendezvous per channel, order-independent: whichever of "a call is held" or "`release()`
 * called" comes second resolves the wait. */
function createGate(): { wait(channel: string): Promise<void>; release(channel: string): void } {
  const waiting = new Map<string, Array<() => void>>();
  const credits = new Map<string, number>();
  return {
    release(channel) {
      const resolve = waiting.get(channel)?.shift();
      if (resolve) resolve();
      else credits.set(channel, (credits.get(channel) ?? 0) + 1);
    },
    wait(channel) {
      const banked = credits.get(channel) ?? 0;
      if (banked > 0) {
        credits.set(channel, banked - 1);
        return Promise.resolve();
      }
      return new Promise((resolve) => {
        const list = waiting.get(channel) ?? [];
        list.push(resolve);
        waiting.set(channel, list);
      });
    },
  };
}

export function createCallMatcher(
  snapshots: readonly ControlSnapshot[],
  config: CallMatcherConfig,
): CallMatcher {
  const log: ControlLogEntry[] = [];
  const misses: CallMiss[] = [];
  const listeners: Array<Parameters<CallMatcher['onAnswered']>[0]> = [];
  const gate = createGate();
  const responders = new Map<string, unknown>();
  const byChannel = new Map<string, ControlSnapshot[]>();
  for (const snap of snapshots) {
    const list = byChannel.get(snap.channel) ?? [];
    list.push(snap);
    byChannel.set(snap.channel, list);
  }
  // Two or more snapshots can share one (channel, args) key on purpose.
  const byKey = new Map<string, Map<string, ControlSnapshot[]>>();
  for (const [channel, list] of byChannel) {
    const grouped = new Map<string, ControlSnapshot[]>();
    for (const snap of list) {
      const key = canonical(snap.args, config.canonicalOptions);
      const group = grouped.get(key) ?? [];
      group.push(snap);
      grouped.set(key, group);
    }
    byKey.set(channel, grouped);
  }
  const cursors = new Map<string, number>();

  function snapshotFor(channel: string, args: unknown): ControlSnapshot | undefined {
    const list = byChannel.get(channel);
    // A channel called with the same args every time has exactly one snapshot and answers
    // regardless of the exact args.
    if (list?.length === 1) return list[0];
    const findSnap = (wanted: unknown): ControlSnapshot | undefined => {
      const key = canonical(wanted, config.canonicalOptions);
      const group = byKey.get(channel)?.get(key);
      if (!group) return undefined;
      const at = cursors.get(`${channel}:${key}`) ?? 0;
      cursors.set(`${channel}:${key}`, at + 1);
      return group[Math.min(at, group.length - 1)];
    };
    return findSnap(args) ?? config.resolveSnapshotFallback?.(channel, args, findSnap);
  }

  function missing(channel: string, args: unknown): CallAnswer {
    const body =
      config.resolveMissingBody?.(channel, byChannel, args) ?? config.wildcardDefaults[channel];
    if (body !== undefined) return { kind: 'value', json: body };
    misses.push({ channel, args });
    return missingSnapshotAnswer(channel, args);
  }

  return {
    call(channel, args) {
      log.push({ channel, args });
      if (responders.has(channel)) {
        return { kind: 'value', json: JSON.stringify(responders.get(channel) ?? null) };
      }
      const snap = snapshotFor(channel, args);
      if (!snap) return missing(channel, args);
      if (!snap.hold) return answerOf(snap);
      return { kind: 'held', answer: gate.wait(channel).then(() => answerOf(snap)) };
    },
    async delivered(channel, args, answer) {
      for (const listener of listeners) await listener(channel, args, answer);
    },
    onAnswered: (listener) => void listeners.push(listener),
    release: gate.release,
    respond: (channel, response) => void responders.set(channel, response),
    log: () => log,
    trace: () =>
      log.map(({ channel, args }) => ({
        channel,
        args: canonical(args, config.canonicalOptions),
      })),
    unmapped(method, args) {
      misses.push({ channel: method, args });
      return missingSnapshotAnswer(method, args);
    },
    misses: () => misses,
  };
}

/** Shape `internal/bridge` writes for a bound method's error: `.message` is `ipcerr.Error`'s
 * JSON, `.cause` the same; `unwrap` reads `.cause` first. */
export function runtimeErrorBody(code: string, message: string, details?: unknown): string {
  const body: Record<string, unknown> = { code, message };
  if (details !== undefined) body.details = details;
  return JSON.stringify({ kind: 'RuntimeError', message: JSON.stringify(body), cause: body });
}

/** The HTTP reply of `POST /wails/runtime` for an answer. */
export const httpReplyOf = (answer: CallAnswer): { status: number; body: string } =>
  answer.kind === 'value'
    ? { status: 200, body: answer.json }
    : {
        status: 422,
        body: runtimeErrorBody(answer.error.code, answer.error.message, answer.error.details),
      };
