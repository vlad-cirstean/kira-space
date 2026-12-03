import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import type { Page, Route } from '@playwright/test';

/**
 * The `/wails/` mock core. The app's `tests/ui/support/mockRuntime.ts` supplies the bound-call
 * table (`FQN_SUFFIX_BY_IPC_KEY`), wildcard defaults and two app-specific hooks
 * (`resolveSnapshotFallback`, `resolveMissingBody`). Path resolution is a parameter, not computed
 * from `__dirname` (see `@workbench/testing/ui/server`).
 */

/** One control-channel snapshot, structurally the app's `ControlSnapshot` in
 *  `tests/ui/support/types.ts` so a fixture type does not come from a test-infra package. */
export interface ControlSnapshot<T = unknown> {
  channel: string;
  args?: unknown;
  response?: T;
  error?: { code: string; message: string; details?: unknown };
  /** Holds this call's reply until the spec calls the handle's `release()` for this channel: a
   *  deterministic way to stage an ordering race. One intercepted call at a time. Never set by a
   *  committed `tests/ipc/**` capture. */
  hold?: boolean;
}

export interface ControlLogEntry {
  channel: string;
  args: unknown;
}

export interface ControlMockHandle {
  /** Every Call this mock actually answered, in order. */
  log(): ControlLogEntry[];
  /** Releases one call on `channel` held with `hold: true`. Safe before the held request reaches
   *  the mock: the release is banked for the next hold, so no race with the network round trip. */
  release(channel: string): void;
  /** From now on answers every call on `channel` with `response`, whatever its snapshots say; a spec
   *  uses it to change what a polled channel returns mid-test. */
  respond(channel: string, response: unknown): void;
}

interface CallRequestBody {
  object: number;
  method: number;
  args?: {
    'call-id': string;
    methodName?: string;
    args?: unknown[];
  };
}

/** `go list` resolves the on-disk path for the version go.mod pins, instead of a hand-written
 *  GOPATH path that goes stale on a bump. `cwd` is the app root, passed in like `server.ts`'s
 *  `distDir`. */
export function resolveWailsRuntimeJsPath(cwd: string): string {
  const wailsModuleDir = execFileSync(
    'go',
    ['list', '-m', '-f', '{{.Dir}}', 'github.com/wailsapp/wails/v3'],
    { cwd, encoding: 'utf8' },
  ).trim();
  return resolve(wailsModuleDir, 'internal/assetserver/bundledassets/runtime.js');
}

/** `FQN_SUFFIX_BY_IPC_KEY`'s IPC-key -> legacy-channel-string, bridge-package-qualified FQN pair,
 *  both directions — the app's `mockRuntime.ts` calls this once with its service table. */
export function buildChannelMaps(
  ipc: Readonly<Record<string, string>>,
  fqnSuffixByIpcKey: Readonly<Record<string, string>>,
  bridgePkg: string,
): {
  channelToFqn: Readonly<Record<string, string>>;
  fqnToChannel: Readonly<Record<string, string>>;
} {
  const channelToFqn: Readonly<Record<string, string>> = Object.freeze(
    Object.fromEntries(
      Object.entries(fqnSuffixByIpcKey).map(([key, suffix]) => [
        ipc[key],
        `${bridgePkg}.${suffix}`,
      ]),
    ),
  );
  const fqnToChannel: Readonly<Record<string, string>> = Object.freeze(
    Object.fromEntries(Object.entries(channelToFqn).map(([channel, fqn]) => [fqn, channel])),
  );
  return { channelToFqn, fqnToChannel };
}

export interface CanonicalOptions {
  /** A key excluded outright regardless of value — a per-window/per-tab/per-terminal id generated
   *  at runtime, never reproducible from a committed fixture. */
  excludeKeys: readonly string[];
  /** True drops a key that survived `excludeKeys` and is not `undefined`. */
  dropKey?: (key: string, value: unknown) => boolean;
}

// Structured clone keeps a key whose value is `undefined`, JSON drops it: both are normalised
// before comparing so a fixture from either transport matches.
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

/** The shape `internal/bridge` writes for a bound method's error: `.message` is `ipcerr.Error`'s
 *  JSON, `.cause` the same `{code, message}` object. `control.ts`'s `unwrap` reads `.cause` first,
 *  so a fixture miss surfaces as a diagnosable `E_FIXTURE_MISS`. */
export function runtimeErrorBody(code: string, message: string, details?: unknown): string {
  const body: Record<string, unknown> = { code, message };
  if (details !== undefined) body.details = details;
  return JSON.stringify({ kind: 'RuntimeError', message: JSON.stringify(body), cause: body });
}

const runtimeJsCache = new Map<string, Buffer>();

async function serveWailsRuntimeJs(route: Route, runtimeJsPath: string): Promise<void> {
  let body = runtimeJsCache.get(runtimeJsPath);
  if (!body) {
    body = await readFile(runtimeJsPath);
    runtimeJsCache.set(runtimeJsPath, body);
  }
  await route.fulfill({ status: 200, contentType: 'text/javascript; charset=utf-8', body });
}

export interface InstallControlMocksConfig {
  fqnToChannel: Readonly<Record<string, string>>;
  wildcardDefaults: Readonly<Record<string, string>>;
  runtimeJsPath: string;
  canonicalOptions: CanonicalOptions;
  /** Called with the live args when the direct (channel, canonical-args) lookup finds no
   *  snapshot. Receives `findSnap` to re-run the lookup against rewritten args. */
  resolveSnapshotFallback?: (
    channel: string,
    callArgs: unknown,
    findSnap: (args: unknown) => ControlSnapshot | undefined,
  ) => ControlSnapshot | undefined;
  /** Called when no snapshot answers a channel, before `wildcardDefaults`. Returns the JSON
   *  response body, or undefined to fall through. */
  resolveMissingBody?: (
    channel: string,
    byChannel: ReadonlyMap<string, ControlSnapshot[]>,
  ) => string | undefined;
}

/**
 * Replaces the control channel's answers at the network layer: `page.route` intercepts every
 * request under `/wails/`, serving the real runtime bundle from disk and answering the bound-call
 * RPC endpoint. The mocked response is what `unwrap`/`trust` in `bridge/rpc.ts` consume, so a
 * frontend spec still exercises that code.
 */
export async function installControlMocks(
  page: Page,
  snapshots: readonly ControlSnapshot[],
  config: InstallControlMocksConfig,
): Promise<ControlMockHandle> {
  const log: ControlLogEntry[] = [];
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
  const responders = new Map<string, unknown>();

  // Rendezvous per channel, order-independent: whichever of "hold arrived" or "release() called"
  // comes second resolves the wait; the first banks its event for the next.
  const heldResolvers = new Map<string, Array<() => void>>();
  const releaseCredits = new Map<string, number>();

  function release(channel: string): void {
    const waiting = heldResolvers.get(channel);
    const resolve = waiting?.shift();
    if (resolve) {
      resolve();
      return;
    }
    releaseCredits.set(channel, (releaseCredits.get(channel) ?? 0) + 1);
  }

  function waitForRelease(channel: string): Promise<void> {
    const credits = releaseCredits.get(channel) ?? 0;
    if (credits > 0) {
      releaseCredits.set(channel, credits - 1);
      return Promise.resolve();
    }
    return new Promise((resolve) => {
      const waiting = heldResolvers.get(channel) ?? [];
      waiting.push(resolve);
      heldResolvers.set(channel, waiting);
    });
  }

  // Split out to keep the route handler under biome's cognitive-complexity cap: the "no snapshot"
  // fallback (miss hook, wildcard table, `E_FIXTURE_MISS`).
  async function fulfillMissingSnapshot(
    route: Route,
    channel: string,
    callArgs: unknown,
  ): Promise<void> {
    const missingBody = config.resolveMissingBody?.(channel, byChannel);
    if (missingBody !== undefined) {
      await route.fulfill({ status: 200, contentType: 'application/json', body: missingBody });
      return;
    }
    const wildcard = config.wildcardDefaults[channel];
    if (wildcard !== undefined) {
      await route.fulfill({ status: 200, contentType: 'application/json', body: wildcard });
      return;
    }
    await route.fulfill({
      status: 422,
      contentType: 'application/json',
      body: runtimeErrorBody(
        'E_FIXTURE_MISS',
        `no fixture snapshot for ${channel} args ${JSON.stringify(callArgs)}`,
      ),
    });
  }

  await page.route('**/wails/**', async (route) => {
    const request = route.request();
    const url = new URL(request.url());

    if (request.method() === 'GET' && url.pathname === '/wails/runtime.js') {
      await serveWailsRuntimeJs(route, config.runtimeJsPath);
      return;
    }

    // runtime.js HEADs this once per page load. A 200 with a non-JavaScript content type mimics a
    // Wails backend without custom assets and avoids a devtools "Failed to load resource" line in
    // specs' console-error collection.
    if (url.pathname === '/wails/custom.js') {
      await route.fulfill({ status: 200, contentType: 'text/plain', body: '' });
      return;
    }

    if (url.pathname !== '/wails/runtime' || request.method() !== 'POST') {
      await route.fulfill({
        status: 501,
        contentType: 'text/plain',
        body: `unmocked ${request.method()} ${url.pathname}`,
      });
      return;
    }

    const body = JSON.parse(request.postData() ?? '{}') as CallRequestBody;
    const methodName = body.args?.methodName;
    const channel = methodName ? config.fqnToChannel[methodName] : undefined;
    const callArgs = body.args?.args?.[0];

    if (!channel) {
      await route.fulfill({
        status: 422,
        contentType: 'application/json',
        body: runtimeErrorBody('E_FIXTURE_MISS', `no CHANNEL_TO_FQN entry for ${methodName}`),
      });
      return;
    }
    log.push({ channel, args: callArgs });

    if (responders.has(channel)) {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(responders.get(channel) ?? null),
      });
      return;
    }

    const grouped = byKey.get(channel);
    const list = byChannel.get(channel) ?? [];
    // A channel called with the same args every time (connectionsList, connectionsStates) has
    // exactly one snapshot and answers regardless of the exact args it was called with.
    function findSnap(args: unknown): ControlSnapshot | undefined {
      if (!grouped) return undefined;
      const key = canonical(args, config.canonicalOptions);
      const group = grouped.get(key);
      if (!group) return undefined;
      const at = cursors.get(`${channel}:${key}`) ?? 0;
      cursors.set(`${channel}:${key}`, at + 1);
      return group[Math.min(at, group.length - 1)];
    }
    const snap =
      list.length === 1
        ? list[0]
        : (findSnap(callArgs) ?? config.resolveSnapshotFallback?.(channel, callArgs, findSnap));
    if (!snap) {
      await fulfillMissingSnapshot(route, channel, callArgs);
      return;
    }
    if (snap.hold) await waitForRelease(channel);
    if (snap.error) {
      await route.fulfill({
        status: 422,
        contentType: 'application/json',
        body: runtimeErrorBody(snap.error.code, snap.error.message, snap.error.details),
      });
      return;
    }
    const responseBody = snap.response === undefined ? 'null' : JSON.stringify(snap.response);
    await route.fulfill({ status: 200, contentType: 'application/json', body: responseBody });
  });

  return {
    log: () => log,
    release,
    respond: (channel, response) => void responders.set(channel, response),
  };
}

/**
 * Delivers a pushed Wails event into a page running real runtime.js, which
 * `installControlMocks` does not cover (it intercepts only the `Call` endpoint). `name` is the
 * channel `bridge/rpc.ts`'s `on(...)` subscribes to; `data` is what that channel's callback expects.
 */
export async function emitWailsEvent(page: Page, name: string, data: unknown): Promise<void> {
  await page.evaluate(
    ({ name, data }) => {
      (
        window as unknown as {
          _wails: { dispatchWailsEvent(e: { name: string; data: unknown }): void };
        }
      )._wails.dispatchWailsEvent({ name, data });
    },
    { name, data },
  );
}
