/**
 * The native channel: a message channel over a Wails stream. A Wails stream carries real
 * `ArrayBuffer`s. `post` never encodes a blob: the client never sends one, only
 * `internal/graphplane` does.
 */
import {
  BLOB_FRAME_DISCRIMINANT,
  MalformedBlobFrameError,
  parseBlobFrameBody,
} from './blobFrame.ts';

// Re-exported so a caller can `instanceof`-check a close reason without importing blobFrame.ts
// directly.
export { MalformedBlobFrameError };

/**
 * The subset of `WebSocket`/Wails' `WailsSocket` this file needs. Every `data`/`code`/`reason`
 * reference below is defensive-cast at the point of use.
 */
export interface StreamSocketLike {
  binaryType: string;
  // Optional: a structural implementer that never exposes readyState (none does today) is treated
  // as CONNECTING until its own onopen fires — see createStreamChannel's open-ack gate (P67b §3.1).
  readonly readyState?: number;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onopen: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onmessage: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onclose: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onerror: ((ev: any) => void) | null;
  // `post()` below only ever sends a string in practice (the client never encodes a blob — this
  // file's own header comment); the wider signature is kept for fidelity to what a real socket
  // accepts, not because anything here constructs an ArrayBuffer to send.
  send(data: string | ArrayBuffer | ArrayBufferView<ArrayBuffer>): void;
  close(): void;
}

export interface StreamChannel {
  post(message: unknown): void;
  onMessage(handler: (message: unknown) => void): () => void;
  close(): void;
  onClose(handler: (err?: Error) => void): () => void;
}

/** Thrown when an inbound frame's body cannot be decoded as JSON and is not a valid blob frame
 *  either */
export class StreamFrameDeliveryError extends Error {
  constructor(reason: string) {
    super(`streamChannel: frame delivery failed: ${reason}`);
    this.name = 'StreamFrameDeliveryError';
  }
}

function decodeFrame(data: ArrayBuffer): unknown {
  const bytes = new Uint8Array(data);
  if (bytes.byteLength > 0 && bytes[0] === BLOB_FRAME_DISCRIMINANT) {
    return parseBlobFrameBody(bytes);
  }
  return JSON.parse(new TextDecoder('utf-8').decode(bytes));
}

const SOCKET_OPEN = 1;

export function createStreamChannel(socket: StreamSocketLike): StreamChannel {
  socket.binaryType = 'arraybuffer';

  let currentHandler: ((message: unknown) => void) | null = null;
  const closeHandlers = new Set<(err?: Error) => void>();

  function fireClose(err?: Error): void {
    for (const handler of [...closeHandlers]) handler(err);
  }

  let phase: 'connecting' | 'open' | 'closed' =
    socket.readyState === SOCKET_OPEN ? 'open' : 'connecting';
  const queued: string[] = [];

  socket.onopen = () => {
    if (phase !== 'connecting') return;
    phase = 'open';
    for (const frame of queued) socket.send(frame);
    queued.length = 0;
  };

  socket.onmessage = (ev: { data: ArrayBuffer }) => {
    try {
      const message = decodeFrame(ev.data);
      if (currentHandler) currentHandler(message);
    } catch (err) {
      socket.close();
      fireClose(err instanceof Error ? err : new StreamFrameDeliveryError(String(err)));
    }
  };
  socket.onclose = () => {
    phase = 'closed';
    queued.length = 0;
    fireClose();
  };
  socket.onerror = () => {
    // An `error` event on a Wails/DOM socket is always followed by `close` — teardown lives in
    // onclose alone, the same posture `port.ts`'s own `socket.onerror` already takes.
  };

  return {
    post(message): void {
      const frame = JSON.stringify(message);
      if (phase === 'open') socket.send(frame);
      else if (phase === 'connecting') queued.push(frame);
      // 'closed': dropped — the peer is gone; onclose has already fired. Settling in-flight
      // streams is the subscriber's job (graphPlane.ts does, on onClose).
    },

    onMessage(handler): () => void {
      currentHandler = handler;
      return () => {
        if (currentHandler === handler) currentHandler = null;
      };
    },

    close(): void {
      socket.close();
    },

    onClose(handler): () => void {
      closeHandlers.add(handler);
      return () => closeHandlers.delete(handler);
    },
  };
}
