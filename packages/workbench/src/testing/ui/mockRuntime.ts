import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import type { Page, Request, Route } from '@playwright/test';
import type { UiPage } from '@workbench/testing/ui/driver/api';
import {
  type CallAnswer,
  type CallMatcher,
  type CallMatcherConfig,
  type CallOutcome,
  type ControlLogEntry,
  type ControlSnapshot,
  createCallMatcher,
  httpReplyOf,
  runtimeErrorBody,
} from './driver/calls.ts';
import {
  otherDriver,
  registerMatcher,
  registerPendingCalls,
  type ServiceAnswer,
} from './driver/web.ts';

export {
  type CanonicalOptions,
  type ControlLogEntry,
  type ControlSnapshot,
  canonical,
  runtimeErrorBody,
} from './driver/calls.ts';

/** The `/wails/` mock core; the app's `tests/ui/support/mockRuntime.ts` adds the bound-call
 * table, wildcard defaults and two app hooks. Path resolution is a parameter. */

export interface ControlMockHandle {
  /** Every Call this mock actually answered, in order. */
  log(): ControlLogEntry[];
  /** Releases one call on `channel` held with `hold: true`; safe before the request arrives,
   * since the release is banked. */
  release(channel: string): void;
  /** From now on answers every call on `channel` with `response`, whatever its snapshots say, to
   * change a polled channel mid-test. */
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

/** `go list` resolves the path of the version go.mod pins, not a GOPATH path that goes stale;
 * `cwd` is the app root. */
export function resolveWailsRuntimeJsPath(cwd: string): string {
  const wailsModuleDir = execFileSync(
    'go',
    ['list', '-m', '-f', '{{.Dir}}', 'github.com/wailsapp/wails/v3'],
    { cwd, encoding: 'utf8' },
  ).trim();
  return resolve(wailsModuleDir, 'internal/assetserver/bundledassets/runtime.js');
}

/** `FQN_SUFFIX_BY_IPC_KEY`'s pairs of IPC key and legacy channel string with bridge-qualified
 * FQN, both directions. */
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

const runtimeJsCache = new Map<string, Buffer>();

/** Publishes the bundle's private event-listener map as `globalThis.__wailsListeners`, so a test
 * can wait until a view has subscribed (`waitForWailsListener`) instead of re-emitting. The bundle
 * is minified: the map's local name comes from the dispatcher (`dispatchWailsEvent=f` ...
 * `function f(e){let t=MAP.get(e.name)`). A bundle shape change fails here, loudly. */
function exposeListeners(bundle: Buffer): Buffer {
  const src = bundle.toString('utf8');
  const dispatcher = /dispatchWailsEvent=(\w+)/.exec(src)?.[1];
  const map = dispatcher
    ? new RegExp(`function ${dispatcher}\\(e\\)\\{let t=(\\w+)\\.get\\(e\\.name\\)`).exec(src)?.[1]
    : undefined;
  if (!map) throw new Error('wails runtime.js: event listener map not found (bundle changed?)');
  return Buffer.from(`${src}\n;globalThis.__wailsListeners=${map};\n`);
}

async function serveWailsRuntimeJs(route: Route, runtimeJsPath: string): Promise<void> {
  let body = runtimeJsCache.get(runtimeJsPath);
  if (!body) {
    body = exposeListeners(await readFile(runtimeJsPath));
    runtimeJsCache.set(runtimeJsPath, body);
  }
  await route.fulfill({ status: 200, contentType: 'text/javascript; charset=utf-8', body });
}

export interface InstallControlMocksConfig extends CallMatcherConfig {
  fqnToChannel: Readonly<Record<string, string>>;
  runtimeJsPath: string;
  /** Runs for each answer the app received, on either driver. */
  onAnswered?: Parameters<CallMatcher['onAnswered']>[0];
}

/** Calls the page has sent and the matcher has neither answered nor held. */
function createInFlight(page: Page): {
  add(request: Request): void;
  remove(request: Request): void;
  idle(): Promise<void>;
} {
  const open = new Set<Request>();
  // A held call released after the browser aborted its request has nothing left to wait for.
  const failed = new WeakSet<Request>();
  const waiting: Array<() => void> = [];
  const drain = (): void => {
    if (open.size > 0) return;
    for (const done of waiting.splice(0)) done();
  };
  page.on('close', () => {
    open.clear();
    drain();
  });
  const remove = (request: Request): void => {
    open.delete(request);
    drain();
  };
  page.on('requestfailed', (request) => {
    failed.add(request);
    remove(request);
  });
  return {
    add: (request) => {
      if (!failed.has(request)) open.add(request);
    },
    remove,
    idle: () =>
      open.size === 0 ? Promise.resolve() : new Promise((done) => void waiting.push(done)),
  };
}

/** The web carrier: `page.route` serves the real runtime bundle and bound-call endpoint, so specs
 * still exercise `unwrap`/`trust`. */
async function serveWebCalls(
  page: Page,
  matcher: CallMatcher,
  config: InstallControlMocksConfig,
): Promise<void> {
  const inFlight = createInFlight(page);
  registerPendingCalls(page, inFlight.idle);
  const answered = new WeakMap<Request, ControlLogEntry & { answer: CallAnswer }>();

  async function answerRuntimeCall(route: Route): Promise<void> {
    const request = route.request();
    const body = JSON.parse(request.postData() ?? '{}') as CallRequestBody;
    const methodName = body.args?.methodName;
    const channel = methodName ? config.fqnToChannel[methodName] : undefined;
    const args = body.args?.args?.[0];

    if (!channel) {
      matcher.unmapped(String(methodName), args);
      await route.fulfill({
        status: 422,
        contentType: 'application/json',
        body: runtimeErrorBody('E_FIXTURE_MISS', `no CHANNEL_TO_FQN entry for ${methodName}`),
      });
      return;
    }
    inFlight.add(request);
    let answer: CallOutcome = matcher.call(channel, args);
    if (answer.kind === 'held') {
      inFlight.remove(request);
      answer = await answer.answer;
      inFlight.add(request);
    }
    answered.set(request, { channel, args, answer });
    await route.fulfill({ contentType: 'application/json', ...httpReplyOf(answer) });
  }

  page.on('requestfinished', async (request) => {
    const call = answered.get(request);
    try {
      if (call) await matcher.delivered(call.channel, call.args, call.answer);
    } catch {
      // page closed mid-request
    }
    // Only now: `delivered` sends the pushes that follow the answer.
    inFlight.remove(request);
  });

  await page.route('**/wails/**', async (route) => {
    const request = route.request();
    const url = new URL(request.url());

    if (request.method() === 'GET' && url.pathname === '/wails/runtime.js') {
      await serveWailsRuntimeJs(route, config.runtimeJsPath);
      return;
    }

    // runtime.js HEADs this once per page load; a 200 with a non-JavaScript content type mimics a
    // Wails backend without custom assets.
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

    await answerRuntimeCall(route);
  });
}

/** Replaces control-channel answers at the transport of the page's driver. */
export async function installControlMocks(
  page: UiPage,
  snapshots: readonly ControlSnapshot[],
  config: InstallControlMocksConfig,
): Promise<ControlMockHandle> {
  const matcher = createCallMatcher(snapshots, config);
  if (config.onAnswered) matcher.onAnswered(config.onAnswered);
  registerMatcher(page, matcher);
  const driver = otherDriver(page);
  if (driver) driver.serveCalls(matcher, config.fqnToChannel);
  else await serveWebCalls(page as Page, matcher, config);

  return {
    log: () => matcher.log(),
    release: matcher.release,
    respond: matcher.respond,
  };
}

/** Answers the bound calls under `prefix` with `answer`, on either driver. Call after
 * `installControlMocks`: the last one served wins. */
export async function serveService(
  page: UiPage,
  prefix: string,
  answer: ServiceAnswer,
): Promise<void> {
  const driver = otherDriver(page);
  if (driver) {
    driver.serveService(prefix, answer);
    return;
  }
  await (page as Page).route('**/wails/runtime', async (route) => {
    const request = route.request();
    if (request.method() !== 'POST') return route.fallback();
    const body = JSON.parse(request.postData() ?? '{}') as CallRequestBody;
    const name = body.args?.methodName;
    if (!name?.startsWith(prefix)) return route.fallback();
    const reply = httpReplyOf(await answer(name.slice(prefix.length), body.args?.args?.[0]));
    await route.fulfill({ contentType: 'application/json', ...reply });
  });
}

/** Resolves once a view has subscribed to `name` through the real runtime's `Events.On`. */
export async function waitForWailsListener(page: UiPage, name: string): Promise<void> {
  const driver = otherDriver(page);
  if (driver) {
    await driver.listenerReady(name);
    return;
  }
  await (page as Page).waitForFunction((n) => {
    const map = (
      globalThis as unknown as {
        __wailsListeners?: Map<string, { length?: number; size?: number }>;
      }
    ).__wailsListeners;
    const found = map?.get(n);
    return (found?.length ?? found?.size ?? 0) > 0;
  }, name);
}

/** Delivers a pushed Wails event into a page running real runtime.js, which
 * `installControlMocks` does not cover (it intercepts only `Call`). */
export async function emitWailsEvent(page: UiPage, name: string, data: unknown): Promise<void> {
  const driver = otherDriver(page);
  if (driver) {
    await driver.emit(name, data);
    return;
  }
  await (page as Page).evaluate(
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
