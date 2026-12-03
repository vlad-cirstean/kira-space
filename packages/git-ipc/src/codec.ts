import type { PackedCommitChunk, StreamKey } from './contract.ts';
import { fromWire as graphChunkFromWire, toWire as graphChunkToWire } from './graphChunkCodec.ts';

// The FlatBuffers seam, keyed on StreamKey: only "graph.stream" carries a schema today, and the never-defaulted switch makes the next stream key a compile error here.

/** `commits` reduced to one tagged `ArrayBuffer` by a schema's `toWire`; `$fb` names the schema and dispatch-wrapper version that produced `d`,
 *  so `decodeStreamPayload` fails loudly on an unknown label instead of misreading bytes. */
interface FlatBufferStreamPayload {
  readonly $fb: string;
  readonly d: ArrayBuffer;
}

function isFlatBufferStreamPayload(value: unknown): value is FlatBufferStreamPayload {
  return (
    value !== null &&
    typeof value === 'object' &&
    typeof (value as { $fb?: unknown }).$fb === 'string'
  );
}

/** `graph.stream`'s chunk envelope, with `commits` still a plain `PackedCommitChunk` (pre-encode) or already wrapped (post-encode);
 *  only `commits`, the 13 byte-carrying fields, moves onto FlatBuffers, since the seven scalars cost ~100 bytes. */
interface GraphStreamEnvelope<TCommits> {
  readonly commits: TCommits;
}

/** Wraps one stream's chunk for the wire: `method` selects the schema's `toWire`, applied only to the `ArrayBuffer`-carrying sub-field.
 *  Every `StreamKey` must be handled; the `never` default fails `tsc` for a new one. */
export function encodeStreamPayload(method: StreamKey, chunk: unknown): unknown {
  switch (method) {
    case 'graph.stream': {
      const envelope = chunk as GraphStreamEnvelope<PackedCommitChunk | FlatBufferStreamPayload>;
      // A relay (the extension host) that never decoded the chunk hands it back already `$fb`-wrapped; re-encoding would be waste.
      if (isFlatBufferStreamPayload(envelope.commits)) {
        if (envelope.commits.$fb !== 'gitwire/1') {
          throw new Error(
            `codec.encodeStreamPayload: unrecognised '$fb' tag '${envelope.commits.$fb}' for 'graph.stream'`,
          );
        }
        return chunk;
      }
      const wrapped: FlatBufferStreamPayload = {
        $fb: 'gitwire/1',
        d: graphChunkToWire(envelope.commits),
      };
      return { ...envelope, commits: wrapped };
    }
    default: {
      const exhaustive: never = method;
      throw new Error(
        `codec.encodeStreamPayload: unhandled stream key ${JSON.stringify(exhaustive)}`,
      );
    }
  }
}

/** Reverses `encodeStreamPayload`. Throws if `payload.commits` is not a recognised `$fb`-tagged
 *  wrapper — a webview built against a stale contract must fail loudly, not render an empty graph. */
export function decodeStreamPayload(method: StreamKey, payload: unknown): unknown {
  switch (method) {
    case 'graph.stream': {
      const envelope = payload as GraphStreamEnvelope<unknown>;
      const wrapped = envelope.commits;
      if (!isFlatBufferStreamPayload(wrapped)) {
        throw new Error(
          "codec.decodeStreamPayload: 'graph.stream' chunk's 'commits' is missing its '$fb' FlatBuffers tag",
        );
      }
      if (wrapped.$fb !== 'gitwire/1') {
        throw new Error(
          `codec.decodeStreamPayload: unrecognised '$fb' tag '${wrapped.$fb}' for 'graph.stream'`,
        );
      }
      return { ...envelope, commits: graphChunkFromWire(wrapped.d) };
    }
    default: {
      const exhaustive: never = method;
      throw new Error(
        `codec.decodeStreamPayload: unhandled stream key ${JSON.stringify(exhaustive)}`,
      );
    }
  }
}
