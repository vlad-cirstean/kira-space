import { mock } from 'bun:test';
import { createFakeSocket, type FakeSocket } from './fakeSocket';

// The single mock.module registration for '/wails/runtime.js' across the whole tests/unit run. Bun's
// module registry is shared by every spec file, so two mock.module calls for one specifier race. Every
// spec whose import chain reaches bridge/port.ts or bridge/control.ts needs this to resolve: control.ts
// pulls in every generated service binding, each importing `Call` from this specifier.
//
// A mock.module call, not a tsconfig "paths" redirect: a "paths" entry makes Bun's resolver hijack the
// specifier before mock.module runs, in every file that reaches it ("Cannot find module" from
// bridge/port.ts). TypeScript also forbids an ambient `declare module` for a path-like specifier, so
// port.ts's and control.ts's imports each carry a suppression directive.
//
// Most specs override `data`'s or `control`'s methods above the transport, so `Call`/`Events` only need
// to exist as named exports. bridge-port.spec.ts is the one spec that drives the Stream transport.
//
// port.ts's `Stream('engine')` runs once per test process (Bun caches port.ts across specs, in
// file-discovery order that is not reliably alphabetical). Pre-registering a fake socket for
// bridge-port.spec.ts was a race: any spec reaching port.ts first (bridge/data.ts,
// workbench/state/engine.ts) locks in a different fake, so the spec drives a socket port.ts never
// sees, every injected event is inert and `ready` times out. Naming specs to sort "right" is a hack.
//
// So nothing bets on load order: `Stream(name)` memoizes one socket per name for whoever asks first,
// and `getStream(name)` (below) exposes that lookup so a spec gets the socket port.ts actually holds
// *after* importing port.ts.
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
 * Returns the fake socket a name's `Stream(name)` call resolved to — creating and
 * memoizing one if nothing has called `Stream(name)` yet. Since `Stream` memoizes per name
 * (above), this is always the exact same object port.ts's own module-scope
 * `const socket = Stream('engine')` is holding, regardless of which spec file's import chain
 * triggered that call first.
 */
export function getStream(name: string): FakeSocket {
  return Stream(name);
}

// Deliberately never settles, rather than rejecting: state/tabs.ts's own module-scope code fires
// an unawaited `control.tabsSave(...)` on tab mutation with no `.catch`, and other state modules
// have similar fire-and-forget calls no spec here is testing — a rejection would surface as an
// unhandled promise rejection attributed to whatever spec happened to be running, even though
// every spec that cares about a bound call's result overrides `control`'s or `data`'s
// own method first (view-state.spec.ts's `(control as any).treeChildren = ...`). A call the test
// genuinely awaits without overriding would hang, which is the correct, loud failure mode instead.
function notImplemented(_what: string): Promise<never> {
  return new Promise(() => {});
}

let callFactory: (...args: unknown[]) => Promise<unknown> = () => notImplemented('Call');

// bridge-unwrap.spec.ts is the one spec that drives a real bound call end to end (to prove every
// control.ts method does run its result through `unwrap`); it calls this before importing
// control.ts and `resetCallFactory()` afterwards, so a later spec's own fire-and-forget calls
// (state/tabs.ts's unawaited `control.tabsSave(...)`) go back to hanging harmlessly instead of
// rejecting into an unrelated spec.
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
