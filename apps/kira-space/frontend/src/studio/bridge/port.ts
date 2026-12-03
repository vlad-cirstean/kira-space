import { decodeFrame } from '@shared/protocol/frame';
import type { PortEvent, PortRequest, PortResponse } from '@shared/protocol/port';
// tsconfig maps this specifier to @wailsio/runtime's types; tests/unit cannot, as a "paths" entry
// breaks Bun's mock.module interception.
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

// One named stream, matching bridge/stream.go's StreamName. Wails supersedes an older page
// generation's session itself, so no generation counter here.
const socket = Stream('engine');
// WailsSocket wraps the payload in a Blob if binaryType === 'blob'; set 'arraybuffer' explicitly to
// avoid a silent-Blob failure.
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
// The stream opens at module scope and `ready` may reject before a handler attaches; this avoids an
// unhandled rejection.
void ready.catch(() => {
  // Reported by initEngineState's own catch; this only marks the rejection handled.
});

// Error frame details are JSON text ({"changed":true}); unparseable text is dropped.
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

// decodeFrame throws on a corrupt frame: no id to reject, so drop it. The try/catch stops DOM
// dispatch swallowing the throw.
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
  // `error` is always followed by `close`, so teardown lives in onclose alone.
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

/**
 * `timeoutMs: null` means no client-side timeout: only a stop button ends a still-running server
 * query.
 */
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
    // send() throws on a CONNECTING socket and drops on a closed one, so wait for the open ack; the
    // timer starts now.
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
