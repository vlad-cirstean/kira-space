/**
 * Blob-frame body for streamChannel.ts, browser-safe. Layout: `0x00 | uint32BE headerLen |
 * headerJSON | blob…`; plain JSON frames start with `{`.
 */

export const BLOB_FRAME_DISCRIMINANT = 0x00;
const BLOB_HEADER_LEN_OFFSET = 1;
const BLOB_HEADER_START = 5;

/** Thrown on a blob frame it cannot parse; never a silent truncation. */
export class MalformedBlobFrameError extends Error {
  constructor(reason: string) {
    super(`blobFrame: malformed blob frame: ${reason}`);
    this.name = 'MalformedBlobFrameError';
  }
}

function isBlobMarker(value: unknown): value is { readonly $blob: true } {
  return (
    value !== null && typeof value === 'object' && (value as { $blob?: unknown }).$blob === true
  );
}

/**
 * Replaces the single `{"$blob":true}` marker in message with blob, walking it as `codec.ts` does.
 */
function substituteBlob(value: unknown, blob: ArrayBuffer, seen: { count: number }): unknown {
  if (isBlobMarker(value)) {
    seen.count++;
    return blob;
  }
  if (Array.isArray(value)) return value.map((item) => substituteBlob(item, blob, seen));
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, substituteBlob(item, blob, seen)]),
    );
  }
  return value;
}

function substituteBlobRoot(message: unknown, blob: ArrayBuffer): unknown {
  const seen = { count: 0 };
  const result = substituteBlob(message, blob, seen);
  if (seen.count === 0) {
    throw new MalformedBlobFrameError('header JSON carries no "$blob" marker');
  }
  if (seen.count > 1) {
    throw new MalformedBlobFrameError('header JSON carries more than one "$blob" marker');
  }
  return result;
}

export function parseBlobFrameBody(body: Uint8Array): unknown {
  if (body.byteLength < BLOB_HEADER_START) {
    throw new MalformedBlobFrameError('frame is too short for a header length');
  }
  const view = new DataView(body.buffer, body.byteOffset, body.byteLength);
  const headerLen = view.getUint32(BLOB_HEADER_LEN_OFFSET, false);
  const headerEnd = BLOB_HEADER_START + headerLen;
  if (headerEnd > body.byteLength) {
    throw new MalformedBlobFrameError('declared header length exceeds the frame');
  }
  const headerBytes = body.subarray(BLOB_HEADER_START, headerEnd);
  const blobBytes = body.subarray(headerEnd);
  // A fresh, exactly-sized ArrayBuffer, never a view into the caller's receive buffer.
  const blob = blobBytes.buffer.slice(
    blobBytes.byteOffset,
    blobBytes.byteOffset + blobBytes.byteLength,
  ) as ArrayBuffer;
  const message: unknown = JSON.parse(new TextDecoder('utf-8').decode(headerBytes));
  return substituteBlobRoot(message, blob);
}
