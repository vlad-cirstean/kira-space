/**
 * `toWire`/`fromWire` for `graph.stream`'s `PackedCommitChunk`, targeted at the `"KIG1"` `gitwire` schema (`packages/shared/protocol/wire.fbs`).
 * Drift guards, each a `tsc` failure:
 *  1. `toWire`'s exhaustive destructure + `Record<string, never>`: a field added to `PackedCommitChunk` and not written.
 *  2. `fromWire`'s annotated return type: a field never read back.
 *  3. `ACCESSOR_BRIDGE`: every `keyof PackedCommitChunk` must be an accessor on the generated table class.
 *  4. The `never`-defaulted `switch` on `DecorationRef.kind`, in both directions.
 */
import * as flatbuffers from 'flatbuffers';
import type { DecorationRef, PackedCommitChunk } from './contract.ts';
import {
  DecorationRef as GeneratedDecorationRef,
  Frame as GeneratedFrame,
  PackedCommitChunk as GeneratedPackedCommitChunk,
  Payload as GeneratedPayload,
  RowDecorations as GeneratedRowDecorations,
} from './generated/gitwire.ts';

const FILE_IDENTIFIER = 'KIG1';

// A field with no accessor makes its property's type `never` below, and assigning `true` to it
// fails `tsc`.

type AccessorBridge = {
  readonly [K in keyof PackedCommitChunk]: K extends keyof GeneratedPackedCommitChunk
    ? true
    : never;
};

const ACCESSOR_BRIDGE: AccessorBridge = {
  from: true,
  to: true,
  shaWidthBytes: true,
  shas: true,
  parentOffsets: true,
  parentShas: true,
  identityIds: true,
  times: true,
  subjectBytes: true,
  subjectOffsets: true,
  dictionaryBase: true,
  dictionary: true,
  decorations: true,
};
void ACCESSOR_BRIDGE;

// toWire

function addDecorationRef(builder: flatbuffers.Builder, ref: DecorationRef): number {
  const kindOffset = builder.createString(ref.kind);
  let nameOffset = 0;
  let isHead = false;
  switch (ref.kind) {
    case 'branch':
      nameOffset = builder.createString(ref.name);
      isHead = ref.isHead;
      break;
    case 'remoteBranch':
    case 'tag':
      nameOffset = builder.createString(ref.name);
      break;
    case 'head':
      break;
    case 'stash':
      nameOffset = builder.createString(String(ref.index));
      break;
    default: {
      const exhaustive: never = ref;
      throw new Error(
        `graphChunkCodec.toWire: unrecognised DecorationRef kind ${JSON.stringify(exhaustive)}`,
      );
    }
  }
  return GeneratedDecorationRef.createDecorationRef(builder, kindOffset, nameOffset, isHead);
}

/** Builds one `gitwire.Frame` FlatBuffer with chunk as its `PackedCommitChunk` payload, `"KIG1"`-identified, as exactly-sized bytes (`asUint8Array()`'s buffer may be larger). */
export function toWire(chunk: PackedCommitChunk): ArrayBuffer {
  const {
    from,
    to,
    shaWidthBytes,
    shas,
    parentOffsets,
    parentShas,
    identityIds,
    times,
    subjectBytes,
    subjectOffsets,
    dictionaryBase,
    dictionary,
    decorations,
    ...rest
  } = chunk;
  // Drift guard 1: a field added to PackedCommitChunk and never destructured above lands here,
  // and assigning it to `Record<string, never>` fails `tsc`.
  const exhaustive: Record<string, never> = rest;
  void exhaustive;

  const builder = new flatbuffers.Builder(1024);

  // Nested tables are built leaf-first: each row's DecorationRefs, then that row's
  // RowDecorations, before the chunk-level `decorations` vector that references them all.
  const rowDecorationOffsets: number[] = [];
  for (const [row, refs] of decorations) {
    const refOffsets = refs.map((ref) => addDecorationRef(builder, ref));
    const refsVector = GeneratedRowDecorations.createRefsVector(builder, refOffsets);
    rowDecorationOffsets.push(
      GeneratedRowDecorations.createRowDecorations(builder, row, refsVector),
    );
  }
  const decorationsVector = GeneratedPackedCommitChunk.createDecorationsVector(
    builder,
    rowDecorationOffsets,
  );

  const dictionaryOffsets = dictionary.map((value) => builder.createString(value));
  const dictionaryVector = GeneratedPackedCommitChunk.createDictionaryVector(
    builder,
    dictionaryOffsets,
  );

  // Every column vector is created even at zero length, so empty columns (a root commit's parentShas) round-trip as zero-length vectors, not FlatBuffers' absent-field default.
  const shasVector = builder.createByteVector(new Uint8Array(shas));
  const parentOffsetsVector = builder.createByteVector(new Uint8Array(parentOffsets));
  const parentShasVector = builder.createByteVector(new Uint8Array(parentShas));
  const identityIdsVector = builder.createByteVector(new Uint8Array(identityIds));
  const timesVector = builder.createByteVector(new Uint8Array(times));
  const subjectBytesVector = builder.createByteVector(new Uint8Array(subjectBytes));
  const subjectOffsetsVector = builder.createByteVector(new Uint8Array(subjectOffsets));

  GeneratedPackedCommitChunk.startPackedCommitChunk(builder);
  GeneratedPackedCommitChunk.addFrom(builder, from);
  GeneratedPackedCommitChunk.addTo(builder, to);
  GeneratedPackedCommitChunk.addShaWidthBytes(builder, shaWidthBytes);
  GeneratedPackedCommitChunk.addShas(builder, shasVector);
  GeneratedPackedCommitChunk.addParentOffsets(builder, parentOffsetsVector);
  GeneratedPackedCommitChunk.addParentShas(builder, parentShasVector);
  GeneratedPackedCommitChunk.addIdentityIds(builder, identityIdsVector);
  GeneratedPackedCommitChunk.addTimes(builder, timesVector);
  GeneratedPackedCommitChunk.addSubjectBytes(builder, subjectBytesVector);
  GeneratedPackedCommitChunk.addSubjectOffsets(builder, subjectOffsetsVector);
  GeneratedPackedCommitChunk.addDictionaryBase(builder, dictionaryBase);
  GeneratedPackedCommitChunk.addDictionary(builder, dictionaryVector);
  GeneratedPackedCommitChunk.addDecorations(builder, decorationsVector);
  const chunkOffset = GeneratedPackedCommitChunk.endPackedCommitChunk(builder);

  GeneratedFrame.startFrame(builder);
  GeneratedFrame.addPayloadType(builder, GeneratedPayload.PackedCommitChunk);
  GeneratedFrame.addPayload(builder, chunkOffset);
  const frameOffset = GeneratedFrame.endFrame(builder);
  GeneratedFrame.finishFrameBuffer(builder, frameOffset);

  const bytes = builder.asUint8Array();
  // A fresh, exactly-sized ArrayBuffer — `asUint8Array()`'s own backing buffer is the builder's
  // internal (over-allocated, growable) one, not sized to the finished message.
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

// fromWire

/** A fresh, exactly-sized `ArrayBuffer` copy of a column, never a view: `appendPacked` does `new Uint32Array(chunk.parentOffsets)`, and a view over the larger FlatBuffer would carry the wrong length.
 *  `null` (an absent vector from a foreign buffer) normalizes to the empty `ArrayBuffer`. */
function copyColumn(view: Uint8Array | null): ArrayBuffer {
  if (view === null) return new ArrayBuffer(0);
  return view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer;
}

function readDecorationRef(ref: GeneratedDecorationRef): DecorationRef {
  const kind = ref.kind();
  if (kind === null) {
    throw new Error('graphChunkCodec.fromWire: DecorationRef.kind is required but was absent');
  }
  switch (kind) {
    case 'branch': {
      const name = ref.name();
      if (name === null) throw new Error("graphChunkCodec.fromWire: 'branch' ref has no name");
      return { kind: 'branch', name, isHead: ref.isHead() };
    }
    case 'remoteBranch': {
      const name = ref.name();
      if (name === null) {
        throw new Error("graphChunkCodec.fromWire: 'remoteBranch' ref has no name");
      }
      return { kind: 'remoteBranch', name };
    }
    case 'tag': {
      const name = ref.name();
      if (name === null) throw new Error("graphChunkCodec.fromWire: 'tag' ref has no name");
      return { kind: 'tag', name };
    }
    case 'head':
      return { kind: 'head' };
    case 'stash': {
      const name = ref.name();
      if (name === null) throw new Error("graphChunkCodec.fromWire: 'stash' ref has no index");
      return { kind: 'stash', index: Number(name) };
    }
    default:
      throw new Error(`graphChunkCodec.fromWire: unrecognised DecorationRef kind '${kind}'`);
  }
}

/** Reads one `PackedCommitChunk` back out of a `toWire` frame; every property is written explicitly (drift guard 2),
 *  so an unread field is a `tsc` error on the return type. */
export function fromWire(buffer: ArrayBuffer): PackedCommitChunk {
  const byteBuffer = new flatbuffers.ByteBuffer(new Uint8Array(buffer));
  if (!GeneratedFrame.bufferHasIdentifier(byteBuffer)) {
    throw new Error(
      `graphChunkCodec.fromWire: buffer is missing the '${FILE_IDENTIFIER}' file identifier`,
    );
  }
  const frame = GeneratedFrame.getRootAsFrame(byteBuffer);
  if (frame.payloadType() !== GeneratedPayload.PackedCommitChunk) {
    throw new Error(
      `graphChunkCodec.fromWire: frame payload type ${frame.payloadType()} is not PackedCommitChunk`,
    );
  }
  const table = frame.payload(new GeneratedPackedCommitChunk());
  if (!table) {
    throw new Error('graphChunkCodec.fromWire: frame has no payload table');
  }

  const decorations: Array<readonly [number, readonly DecorationRef[]]> = [];
  for (let i = 0; i < table.decorationsLength(); i++) {
    const rowDecorations = table.decorations(i);
    if (!rowDecorations) {
      throw new Error('unreachable: decorationsLength() disagreed with decorations(i)');
    }
    const refs: DecorationRef[] = [];
    for (let j = 0; j < rowDecorations.refsLength(); j++) {
      const ref = rowDecorations.refs(j);
      if (!ref) throw new Error('unreachable: refsLength() disagreed with refs(j)');
      refs.push(readDecorationRef(ref));
    }
    decorations.push([rowDecorations.row(), refs]);
  }

  const dictionary: string[] = [];
  for (let i = 0; i < table.dictionaryLength(); i++) dictionary.push(table.dictionary(i));

  return {
    from: table.from(),
    to: table.to(),
    shaWidthBytes: table.shaWidthBytes(),
    shas: copyColumn(table.shasArray()),
    parentOffsets: copyColumn(table.parentOffsetsArray()),
    parentShas: copyColumn(table.parentShasArray()),
    identityIds: copyColumn(table.identityIdsArray()),
    times: copyColumn(table.timesArray()),
    subjectBytes: copyColumn(table.subjectBytesArray()),
    subjectOffsets: copyColumn(table.subjectOffsetsArray()),
    dictionaryBase: table.dictionaryBase(),
    dictionary,
    decorations,
  };
}
