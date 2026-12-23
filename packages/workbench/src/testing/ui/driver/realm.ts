/** Where the in-page mocks of a GPUI run live: a `vm` realm with the few browser globals they use,
 * on a virtual clock. The same self-contained mock functions that the web run injects into its page
 * run here unchanged; `fetch` ends in the call carrier and a Wails event goes to the host. */
import { createContext, runInContext } from 'node:vm';

/** The driver's half of the virtual clock: timers of the mocks, fired as the host's time passes. */
export function createTimers() {
  const pending = new Map<number, { due: number; run: () => void }>();
  let nextId = 1;
  let now = 0;
  const due = (): Array<[number, { due: number; run: () => void }]> =>
    [...pending].filter(([, t]) => t.due <= now).sort(([a, x], [b, y]) => x.due - y.due || a - b);
  return {
    get now() {
      return now;
    },
    pass(ms: number): void {
      now += ms;
    },
    set(run: () => void, ms = 0): number {
      const id = nextId++;
      pending.set(id, { due: now + Math.max(0, ms), run });
      return id;
    },
    clear(id: number): void {
      pending.delete(id);
    },
    /** Milliseconds until the next timer, `null` with none. */
    nextDelay(): number | null {
      if (pending.size === 0) return null;
      return Math.max(0, Math.min(...[...pending.values()].map((t) => t.due)) - now);
    },
    /** Runs the timers that are due; false when none was. */
    runDue(): boolean {
      const ready = due();
      for (const [id, timer] of ready) {
        if (pending.delete(id)) timer.run();
      }
      return ready.length > 0;
    },
  };
}

export type Timers = ReturnType<typeof createTimers>;

export type MockFetch = (input: unknown, init?: RequestInit) => Promise<Response>;

export interface MockSocket {
  readyState: number;
  onopen: ((ev: unknown) => void) | null;
  onmessage: ((ev: { data: ArrayBuffer }) => void) | null;
  onclose: ((ev: unknown) => void) | null;
  send(data: string): void;
  close(): void;
}

export interface Realm {
  /** Runs a script source, or `(fn)(arg)` with `arg` passed as JSON, as an init script does. */
  addScript(script: string, arg?: unknown): void;
  evaluate(run: (arg: never) => unknown, arg: unknown): Promise<unknown>;
  fetch(url: string, init: RequestInit): Promise<Response>;
  openSocket(name: string): MockSocket | undefined;
}

export function createRealm(options: {
  timers: Timers;
  fetch: MockFetch;
  emit: (name: string, data: unknown) => void;
}): Realm {
  const { timers, emit } = options;
  const context = createContext({
    setTimeout: (run: (...args: unknown[]) => void, ms?: number, ...args: unknown[]) =>
      timers.set(() => run(...args), ms),
    clearTimeout: (id: number) => timers.clear(id),
    queueMicrotask,
    EventTarget,
    Event,
    MessageEvent,
    TextEncoder,
    TextDecoder,
    URL,
    Response,
    DOMException,
    AbortController,
    atob,
    btoa,
    console,
    structuredClone,
    location: { href: 'http://kira.gpui/' },
    fetch: options.fetch,
  });
  runInContext('globalThis.window = globalThis', context);
  const global = runInContext('globalThis', context) as {
    fetch: MockFetch;
    _wails?: {
      dispatchWailsEvent?: (event: { name: string; data: unknown }) => void;
      streamFactory?: (name: string) => MockSocket | undefined;
    };
  };
  global._wails = { dispatchWailsEvent: ({ name, data }) => emit(name, data) };

  return {
    addScript(script, arg) {
      if (arg === undefined) runInContext(script, context);
      else runInContext(`(${script})(${JSON.stringify(arg)})`, context);
    },
    async evaluate(run, arg) {
      const inside = runInContext(`(${run.toString()})`, context) as (value: unknown) => unknown;
      // Copied out, as a browser's `evaluate` result is.
      return structuredClone(await inside(arg));
    },
    fetch: (url, init) => global.fetch(url, init),
    openSocket: (name) => global._wails?.streamFactory?.(name),
  };
}
