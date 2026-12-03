import { mock } from 'bun:test';
import { createFakeSocket, type FakeSocket } from './fakeSocket';

// Single mock.module registration for '/wails/runtime.js': Bun's registry is shared by every spec,
// so two registrations race. A "paths" redirect fails: Bun's resolver hijacks the specifier first
// and TypeScript forbids an ambient `declare module` for it. `Stream(name)` memoizes one socket per
// name, since pre-registering a fake raced across specs.
const streams = new Map<string, FakeSocket>();

export function Stream(name: string): FakeSocket {
  let socket = streams.get(name);
  if (!socket) {
    socket = createFakeSocket();
    streams.set(name, socket);
  }
  return socket;
}

/** The socket port.ts's module-scope `Stream('engine')` holds, whichever spec called first. */
export function getStream(name: string): FakeSocket {
  return Stream(name);
}

// Never settles, not rejects: module-scope fire-and-forget `control` calls have no `.catch`, so a
// rejection would hit an unrelated spec.
function notImplemented(_what: string): Promise<never> {
  return new Promise(() => {});
}

let callFactory: (...args: unknown[]) => Promise<unknown> = () => notImplemented('Call');

// bridge-unwrap.spec.ts calls this before importing control.ts and `resetCallFactory()` after, so
// later fire-and-forget calls hang harmlessly again.
export function setCallFactory(f: (...args: unknown[]) => Promise<unknown>): void {
  callFactory = f;
}
export function resetCallFactory(): void {
  callFactory = () => notImplemented('Call');
}

// The real runtime attaches ByName/ByID onto the Call function itself; the stub mirrors that shape.
function Call(...args: unknown[]): Promise<unknown> {
  return callFactory(...args);
}
Call.ByName = (...args: unknown[]): Promise<unknown> => callFactory(...args);
Call.ByID = (...args: unknown[]): Promise<unknown> => callFactory(...args);

const eventHandlers = new Map<string, Set<(event: { data: unknown }) => void>>();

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
