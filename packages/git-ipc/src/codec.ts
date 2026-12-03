import type { PackedCommitChunk, StreamKey } from './contract.ts';
import { fromWire as graphChunkFromWire, toWire as graphChunkToWire } from './graphChunkCodec.ts';

// The FlatBuffers seam keyed on StreamKey: only "graph.stream" has a schema; the never-defaulted
// switch breaks the build for the next key.

/**
 * `commits` as one tagged `ArrayBuffer`; `$fb` names the schema version, so decoding fails loudly
 * on an unknown label.
 */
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

/**
 * `graph.stream`'s chunk envelope, `commits` plain (pre-encode) or wrapped (post-encode); only
 * `commits` moves onto FlatBuffers.
 */
interface GraphStreamEnvelope<TCommits> {
  readonly commits: TCommits;
}

/**
 * Wraps one stream's chunk for the wire; every `StreamKey` must be handled, as the `never` default
 * fails `tsc`.
 */
export function encodeStreamPayload(method: StreamKey, chunk: unknown): unknown {
  switch (method) {
    case 'graph.stream': {
      const envelope = chunk as GraphStreamEnvelope<PackedCommitChunk | FlatBufferStreamPayload>;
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

/**
 * Reverses `encodeStreamPayload`; throws on a `payload.commits` that is not `$fb`-tagged, so a
 * stale webview fails loudly.
 */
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
