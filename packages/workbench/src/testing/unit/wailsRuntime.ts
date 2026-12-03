import { mock } from 'bun:test';
import { createFakeSocket, type FakeSocket } from './fakeSocket';

// The single mock.module registration for '/wails/runtime.js' across the tests/unit run. Bun's
// module registry is shared by every spec file, so two mock.module calls for one specifier race.
// Every spec whose import chain reaches bridge/port.ts or bridge/control.ts needs it: control.ts
// pulls in every generated service binding, each importing `Call` from this specifier.
//
// A mock.module call, not a tsconfig "paths" redirect: a "paths" entry makes Bun's resolver hijack
// the specifier before mock.module runs ("Cannot find module" from bridge/port.ts), and TypeScript
// forbids an ambient `declare module` for a path-like specifier, so port.ts's and control.ts's
// imports each carry a suppression directive.
//
// Most specs override `data`'s or `control`'s methods above the transport, so `Call`/`Events` only
// need to exist as named exports. bridge-port.spec.ts is the one spec driving the Stream transport.
//
// port.ts's `Stream('engine')` runs once per test process (Bun caches port.ts across specs, in a
// file-discovery order that is not reliably alphabetical). Pre-registering a fake socket for
// bridge-port.spec.ts raced: a spec reaching port.ts first (bridge/data.ts,
// workbench/state/engine.ts) locks in a different fake, so injected events were inert and `ready`
// timed out. So nothing bets on load order: `Stream(name)` memoizes one socket per name for
// whoever asks first, and `getStream(name)` exposes the socket port.ts holds, after importing port.ts.
const streams = new Map<string, FakeSocket>();

export function Stream(name: string): FakeSocket {
  let socket = streams.get(name);
  if (!socket) {
    socket = createFakeSocket();
    streams.set(name, socket);
  }
  return socket;
}

/**
 * Returns the fake socket a name's `Stream(name)` resolved to, creating and memoizing one if
 * nothing called it yet. `Stream` memoizes per name, so this is the same object port.ts's
 * module-scope `const socket = Stream('engine')` holds, whichever spec's import chain called first.
 */
export function getStream(name: string): FakeSocket {
  return Stream(name);
}

// Never settles, rather than rejecting: state/tabs.ts's module-scope code fires an unawaited
// `control.tabsSave(...)` with no `.catch`, and other state modules have similar fire-and-forget
// calls, so a rejection would surface as an unhandled rejection in whatever spec is running. A spec
// that cares about a bound call's result overrides `control`'s or `data`'s method first
// (view-state.spec.ts's `(control as any).treeChildren = ...`); an unmocked awaited call hangs,
// the correct loud failure.
function notImplemented(_what: string): Promise<never> {
  return new Promise(() => {});
}

let callFactory: (...args: unknown[]) => Promise<unknown> = () => notImplemented('Call');

// bridge-unwrap.spec.ts drives a real bound call end to end (to prove every control.ts method runs
// its result through `unwrap`): it calls this before importing control.ts and `resetCallFactory()`
// afterwards, so later fire-and-forget calls (state/tabs.ts's `control.tabsSave(...)`) hang
// harmlessly again instead of rejecting into an unrelated spec.
export function setCallFactory(f: (...args: unknown[]) => Promise<unknown>): void {
  callFactory = f;
}
export function resetCallFactory(): void {
  callFactory = () => notImplemented('Call');
}

// The generated bindings do `import { Call as $Call } from '/wails/runtime.js'` then call
// `$Call.ByName(...)` — the real bundled runtime attaches ByName/ByID onto the Call function
// object itself, so the stub mirrors that shape rather than exporting them as siblings.
function Call(...args: unknown[]): Promise<unknown> {
  return callFactory(...args);
}
Call.ByName = (...args: unknown[]): Promise<unknown> => callFactory(...args);
Call.ByID = (...args: unknown[]): Promise<unknown> => callFactory(...args);

const eventHandlers = new Map<string, Set<(event: { data: unknown }) => void>>();

/** Delivers a Go-pushed event to every `Events.On` subscriber of `name`. */
export function emitWailsEvent(name: string, data: unknown): void {
  for (const handler of [...(eventHandlers.get(name) ?? [])]) handler({ data });
}

const Events = {
  On: (name: string, handler: (event: { data: unknown }) => void): (() => void) => {
    let handlers = eventHandlers.get(name);
    if (!handlers) {
      handlers = new Set();
      eventHandlers.set(name, handlers);
    }
    handlers.add(handler);
    return () => {
      handlers.delete(handler);
    };
  },
};

mock.module('/wails/runtime.js', () => ({ Stream, Call, Events }));
