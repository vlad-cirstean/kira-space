/** Stand-in for the `Stream("engine")` socket; a real `EventTarget` because `Stream` binds
 * `addEventListener`. Dependency-free, so Playwright `addInitScript` can inline it. */
export interface FakeSocket extends EventTarget {
  readyState: number;
  binaryType: string;
  onopen: (() => void) | null;
  onmessage: ((ev: MessageEvent) => void) | null;
  onclose: (() => void) | null;
  onerror: (() => void) | null;
  send(value: unknown): void;
  close(): void;
  /** Every value passed to `send`, in order. Always the already-stringified JSON frame
   *  (`port.ts` calls `JSON.stringify` before `send`), real `Stream` or this fake alike. */
  sent: unknown[];
  /** Test control: moves to OPEN and fires `onopen`. */
  __open(): void;
  /** Test control: delivers a raw FlatBuffers frame as if it arrived from Go. */
  __message(data: ArrayBuffer): void;
  /** Test control: moves to CLOSED and fires `onclose`. */
  __close(): void;
}

const CONNECTING = 0;
const OPEN = 1;
const CLOSED = 3;

// Mirrors stream.js's `defineHandlerProperty`: an `on<type>` accessor via `addEventListener`, so
// assignment and `addEventListener` listeners both fire.
function defineHandlerProperty(target: EventTarget, type: string): void {
  let current: EventListener | null = null;
  Object.defineProperty(target, `on${type}`, {
    get: () => current,
    set(fn: unknown) {
      if (current) target.removeEventListener(type, current);
      current = typeof fn === 'function' ? (fn as EventListener) : null;
      if (current) target.addEventListener(type, current);
    },
    configurable: true,
    enumerable: true,
  });
}

class FakeSocketImpl extends EventTarget {
  readyState = CONNECTING;
  binaryType = 'arraybuffer';
  sent: unknown[] = [];
  declare onopen: (() => void) | null;
  declare onmessage: ((ev: MessageEvent) => void) | null;
  declare onclose: (() => void) | null;
  declare onerror: (() => void) | null;

  constructor() {
    super();
    for (const type of ['open', 'message', 'close', 'error']) {
      defineHandlerProperty(this, type);
    }
  }

  send(value: unknown): void {
    this.sent.push(value);
  }

  close(): void {
    this.__close();
  }

  __open(): void {
    this.readyState = OPEN;
    this.dispatchEvent(new Event('open'));
  }

  __message(data: ArrayBuffer): void {
    this.dispatchEvent(new MessageEvent('message', { data }));
  }

  __close(): void {
    this.readyState = CLOSED;
    this.dispatchEvent(new Event('close'));
  }
}

export function createFakeSocket(): FakeSocket {
  return new FakeSocketImpl() as unknown as FakeSocket;
}
