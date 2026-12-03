/** A message channel over a Wails stream of real `ArrayBuffer`s; `post` never encodes a blob. */
import {
  BLOB_FRAME_DISCRIMINANT,
  MalformedBlobFrameError,
  parseBlobFrameBody,
} from './blobFrame.ts';

export { MalformedBlobFrameError };

export interface StreamSocketLike {
  binaryType: string;
  // Optional: an implementer without readyState is treated as CONNECTING until its onopen fires.
  readonly readyState?: number;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onopen: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onmessage: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onclose: ((ev: any) => void) | null;
  // biome-ignore lint/suspicious/noExplicitAny: cross-project structural type — see interface doc above.
  onerror: ((ev: any) => void) | null;
  send(data: string | ArrayBuffer | ArrayBufferView<ArrayBuffer>): void;
  close(): void;
}

export interface StreamChannel {
  post(message: unknown): void;
  onMessage(handler: (message: unknown) => void): () => void;
  close(): void;
  onClose(handler: (err?: Error) => void): () => void;
}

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
    // An `error` event is always followed by `close`; teardown lives in onclose alone.
  };

  return {
    post(message): void {
      const frame = JSON.stringify(message);
      if (phase === 'open') socket.send(frame);
      else if (phase === 'connecting') queued.push(frame);
      // 'closed': the peer is gone and onclose has fired; settling in-flight streams is the
      // subscriber's job.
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
