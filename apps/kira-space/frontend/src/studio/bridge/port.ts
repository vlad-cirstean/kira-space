import { decodeFrame } from '@shared/protocol/frame';
import type { PortEvent, PortRequest, PortResponse } from '@shared/protocol/port';
// tsconfig.web.json maps this specifier to @wailsio/runtime's types; tests/unit/tsconfig.json cannot (a "paths" entry breaks Bun's mock.module interception, see @workbench/testing/unit/wailsRuntime), and TypeScript forbids an ambient `declare module` for a path-like specifier.
// The suppress-if-present directive is used because the require-an-error kind fails as unused where the import resolves.
// biome-ignore lint/suspicious/noTsIgnore: an "unused directive" kind fails where this resolves fine (see comment above)
// @ts-ignore
import { Stream } from '/wails/runtime.js';

const DEFAULT_TIMEOUT_MS = 30_000;

interface PendingRequest {
  resolve: (payload: unknown) => void;
  reject: (err: Error & { code?: string }) => void;
  timer: ReturnType<typeof setTimeout> | null;
}

let nextId = 1;
const pending = new Map<number, PendingRequest>();
const eventListeners = new Map<string, Set<(payload: unknown) => void>>();

// One named stream, matching bridge/stream.go's StreamName. Wails supersedes an older page generation's session itself (stream.ts WailsSocket._closed + the poll loop it aborts), so nothing here re-implements a generation counter.
const socket = Stream('engine');
// WailsSocket wraps the payload in a Blob if binaryType === 'blob'; 'arraybuffer' is set explicitly to remove a silent-Blob failure across WailsSocket, native WebSocket and the test mock.
socket.binaryType = 'arraybuffer';

let closed = false;

function rejectAllPending(message: string): void {
  for (const [id, req] of pending) {
    if (req.timer) clearTimeout(req.timer);
    req.reject(new Error(message));
    pending.delete(id);
  }
}

let resolveReady!: () => void;
let rejectReady!: (err: Error) => void;
export const ready = new Promise<void>((resolve, reject) => {
  resolveReady = resolve;
  rejectReady = reject;
});
// The stream opens at module scope and `ready` may reject before a handler attaches; without this a failed open is an unhandled rejection rather than the error `initEngineState`'s catch reports.
void ready.catch(() => {
  // Reported by initEngineState's own catch; this only marks the rejection as handled.
});

// The error frame's details are JSON text ({"changed":true}); unparseable text is dropped.
function parseDetails(text: string | undefined): unknown {
  if (text === undefined) return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

function handleMessage(message: PortResponse | PortEvent): void {
  if (message.kind === 'evt') {
    for (const cb of eventListeners.get(message.topic) ?? []) cb(message.payload);
    return;
  }
  const req = pending.get(message.id);
  if (!req) return;
  pending.delete(message.id);
  if (req.timer) clearTimeout(req.timer);
  if (message.ok) {
    req.resolve(message.payload);
  } else {
    const err: Error & { code?: string; details?: unknown } = new Error(message.error.message);
    err.code = message.error.code;
    err.details = parseDetails(message.error.details);
    req.reject(err);
  }
}

socket.onopen = () => resolveReady();

// decodeFrame still throws on a structurally corrupt or truncated frame (wrong "KIF1" identifier, missing envelope field). No id exists to reject a pending request with, so the frame is dropped; the try/catch is needed because this callback runs from DOM event dispatch, which swallows a throw as an uncaught error and would leave a pending request hanging forever.
// A `res` frame whose payload fails to decode has a known id: decodeFrame resolves it as an ordinary `{ok:false}` response, so nothing here catches that case.
socket.onmessage = (ev: MessageEvent<unknown>) => {
  try {
    handleMessage(decodeFrame(new Uint8Array(ev.data as ArrayBuffer)));
  } catch {
    // Dropped.
  }
};

socket.onclose = () => {
  closed = true;
  rejectReady(new Error('engine stream closed'));
  rejectAllPending('engine stream closed before this request answered');
};
socket.onerror = () => {
  // `error` is always followed by `close`, so the teardown lives in onclose alone rather than
  // being duplicated and having to be made idempotent.
};

export function onPortEvent(topic: string, cb: (payload: unknown) => void): () => void {
  let set = eventListeners.get(topic);
  if (!set) {
    set = new Set();
    eventListeners.set(topic, set);
  }
  set.add(cb);
  return () => set?.delete(cb);
}

/** `timeoutMs: null` means no client-side timeout: a stop button, never a timeout, ends a still-running server query. */
export function request(
  op: string,
  payload: unknown = null,
  opts?: { timeoutMs?: number | null },
): Promise<unknown> {
  if (closed) return Promise.reject(new Error('engine stream is closed'));
  const id = nextId++;
  const timeoutMs = opts?.timeoutMs === undefined ? DEFAULT_TIMEOUT_MS : opts.timeoutMs;
  return new Promise((resolve, reject) => {
    const timer =
      timeoutMs === null
        ? null
        : setTimeout(() => {
            pending.delete(id);
            reject(new Error(`engine request "${op}" timed out`));
          }, timeoutMs);
    pending.set(id, { resolve, reject, timer });
    const req: PortRequest = { kind: 'req', id, op, payload };
    // send() throws on a CONNECTING socket and silently drops on a closed one, so send waits for the open ack. The timer starts now, not after the ack: a request during a slow open must still time out on the caller's schedule.
    ready.then(
      () => {
        if (!closed) socket.send(JSON.stringify(req));
      },
      (err) => {
        pending.delete(id);
        if (timer) clearTimeout(timer);
        reject(err as Error);
      },
    );
  });
}
