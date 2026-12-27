export type TypeClass = 'number' | 'text' | 'boolean' | 'temporal' | 'binary' | 'json' | 'other';

export interface ColumnDescriptor {
  name: string;
  dataType: string;
  typeClass: TypeClass;
  nullable: boolean;
  isPrimaryKey: boolean;
  /**
   * Generated column (SQLite VIRTUAL/STORED, ClickHouse MATERIALIZED/ALIAS): the server refuses an
   * explicit value, so insert paths skip it; false where undetected.
   */
  generated: boolean;
}

/**
 * One column of one page: three exactly-sized buffers, no per-row object. Row i's text is
 * `utf8.decode(data.subarray(offsets[i], offsets[i + 1]))`; row i is NULL when `(nulls[i >> 3] & (1
 * << (i & 7))) !== 0`. NULL and empty string share equal offsets, so only the bitset tells them
 * apart.
 */
export interface TextColumnChunk {
  data: Uint8Array; // packed UTF-8, exactly-sized ArrayBuffer
  offsets: Uint32Array; // rowCount + 1 entries
  nulls: Uint8Array; // ceil(rowCount / 8) bytes
  /** Sorted row indices whose text was cut at MAX_CELL_BYTES. */
  truncated: Uint32Array;
  /** Sorted row indices whose text is base64 of non-UTF-8 bytes. Absent when none. */
  binary?: Uint32Array;
}

export interface PagePosition {
  /** Absolute row offset for an offset query; null for a keyset page. */
  offset: number | null;
  /**
   * Unread: no consumer of `position.pageSize`. Adapters write requested or served size, which
   * differ by design; deleting it touches eleven adapters.
   */
  pageSize: number;
  hasMore: boolean;
  nextToken: string | null;
  prevToken: string | null;
  strategy: 'keyset' | 'offset' | 'cursor' | 'offsetWindow' | 'batch';
  /** Console result stopped at the result cap; more rows existed. Absent == false. */
  truncated?: boolean;
}

export interface TabularPage {
  kind: 'tabular';
  columns: ColumnDescriptor[];
  rowCount: number;
  chunks: TextColumnChunk[]; // index-aligned with `columns`
  position: PagePosition;
  truncatedCells: number;
  /** Measured, not estimated: L2 budgets against it. */
  byteSize: number;
  fetchedAt: number; // epoch ms
}

export interface DocumentPage {
  kind: 'document';
  position: PagePosition;
  ids: TextColumnChunk;
  bodies: TextColumnChunk;
  rowCount: number;
  byteSize: number;
  fetchedAt: number; // epoch ms
}

/** One row per key element, or one row for a string. */
export interface KeyValuePage {
  kind: 'keyvalue';
  position: PagePosition;
  redisType: 'string' | 'hash' | 'list' | 'set' | 'zset' | 'stream' | 'object';
  ttlMs: number | null;
  memoryBytes: number | null;
  fields: TextColumnChunk;
  values: TextColumnChunk;
  rowCount: number;
  byteSize: number;
  fetchedAt: number; // epoch ms
}

/**
 * One row per message/record. `visibilityTimeoutSeconds` is SQS-only whole-page metadata (null for
 * Kafka).
 */
export interface StreamPage {
  kind: 'stream';
  position: PagePosition;
  keys: TextColumnChunk;
  headers: TextColumnChunk;
  attrs: TextColumnChunk;
  timestamps: TextColumnChunk;
  bodies: TextColumnChunk;
  rowCount: number;
  byteSize: number;
  fetchedAt: number; // epoch ms
  visibilityTimeoutSeconds: number | null;
  /** SQS redrive policy limit; null when none (and for Kafka). */
  maxReceiveCount: number | null;
}

export type Page = TabularPage | DocumentPage | KeyValuePage | StreamPage;

const MAX_CELL_BYTES = 64 * 1024;
/**
 * Per-value budget for one explicitly requested row (`singleRow`), and the ceiling on an object
 * body fetched and rendered at all.
 */
const SINGLE_ROW_MAX_BYTES = MAX_CELL_BYTES * 64; // 1 MB

// 5 GiB

function bitsetBytes(rowCount: number): number {
  return Math.ceil(rowCount / 8);
}

function truncateUtf8ToBoundary(
  bytes: Uint8Array<ArrayBuffer>,
  maxBytes: number,
): Uint8Array<ArrayBuffer> {
  let end = maxBytes;
  // A continuation byte (10xxxxxx) at `end` means the cut lands mid-sequence; back off to the
  // leading byte and drop the incomplete code point.
  while (end > 0 && (bytes[end] & 0xc0) === 0x80) end--;
  return bytes.subarray(0, end);
}

function chunkByteSize(chunk: TextColumnChunk): number {
  return (
    chunk.data.byteLength +
    chunk.offsets.byteLength +
    chunk.nulls.byteLength +
    chunk.truncated.byteLength +
    (chunk.binary?.byteLength ?? 0)
  );
}

// Measured; L2's budget is only as honest as this number.
const COLUMN_ENVELOPE_BYTES = 64;

export function pageByteSize(page: TabularPage): number {
  let total = 0;
  for (let i = 0; i < page.chunks.length; i++) {
    const chunk = page.chunks[i];
    const column = page.columns[i];
    total += chunkByteSize(chunk) + (column.name.length + column.dataType.length) * 2;
    total += COLUMN_ENVELOPE_BYTES;
  }
  return total;
}

/**
 * Accumulates rows into growable scratch; copies to exactly-sized buffers only at `finish()` (a
 * view over an oversized buffer clones the slack).
 */
class ColumnScratch {
  private buffer = new Uint8Array(256);
  private used = 0;
  private readonly rowStart: number[] = [0];
  private readonly isNullRow: boolean[] = [];
  private readonly truncatedRows = new Set<number>();

  private grow(extra: number): void {
    if (this.used + extra <= this.buffer.length) return;
    let size = this.buffer.length * 2;
    while (size < this.used + extra) size *= 2;
    const next = new Uint8Array(size);
    next.set(this.buffer.subarray(0, this.used));
    this.buffer = next;
  }

  appendValue(
    value: string | null,
    row: number,
    encoder: TextEncoder,
    maxBytes: number = MAX_CELL_BYTES,
  ): boolean {
    if (value === null) {
      this.isNullRow.push(true);
      this.rowStart.push(this.used);
      return false;
    }
    this.isNullRow.push(false);
    let bytes = encoder.encode(value);
    let truncated = false;
    if (bytes.length > maxBytes) {
      bytes = truncateUtf8ToBoundary(bytes, maxBytes);
      this.truncatedRows.add(row);
      truncated = true;
    }
    this.grow(bytes.length);
    this.buffer.set(bytes, this.used);
    this.used += bytes.length;
    this.rowStart.push(this.used);
    return truncated;
  }

  finish(rowCount: number, reversed: boolean): TextColumnChunk {
    const nulls = new Uint8Array(bitsetBytes(rowCount));
    const offsets = new Uint32Array(rowCount + 1);
    const data = new Uint8Array(this.used);
    const truncated: number[] = [];

    let cursor = 0;
    for (let newRow = 0; newRow < rowCount; newRow++) {
      const oldRow = reversed ? rowCount - 1 - newRow : newRow;
      const start = this.rowStart[oldRow];
      const end = this.rowStart[oldRow + 1];
      const len = end - start;
      if (len > 0) data.set(this.buffer.subarray(start, end), cursor);
      cursor += len;
      offsets[newRow + 1] = cursor;
      if (this.isNullRow[oldRow]) nulls[newRow >> 3] |= 1 << (newRow & 7);
      if (this.truncatedRows.has(oldRow)) truncated.push(newRow);
    }
    truncated.sort((a, b) => a - b);
    return { data, offsets, nulls, truncated: new Uint32Array(truncated) };
  }
}

export interface TabularPageBuilder {
  appendRow(values: readonly (string | null)[]): void;
  /** Reverses accumulated rows before finishing; used by a keyset 'before' page. */
  reverse(): void;
  finish(position: PagePosition): TabularPage;
}

export function createTabularPageBuilder(columns: ColumnDescriptor[]): TabularPageBuilder {
  const scratches = columns.map(() => new ColumnScratch());
  const encoder = new TextEncoder();
  let rowCount = 0;
  let reversed = false;
  let truncatedCells = 0;

  return {
    appendRow(values) {
      if (values.length !== columns.length) {
        throw new Error(`row has ${values.length} values, expected ${columns.length} columns`);
      }
      const row = rowCount;
      for (let i = 0; i < columns.length; i++) {
        if (scratches[i].appendValue(values[i] ?? null, row, encoder)) truncatedCells++;
      }
      rowCount++;
    },
    reverse() {
      reversed = true;
    },
    finish(position) {
      const chunks = scratches.map((s) => s.finish(rowCount, reversed));
      const page: TabularPage = {
        kind: 'tabular',
        columns,
        rowCount,
        chunks,
        position,
        truncatedCells,
        byteSize: 0,
        fetchedAt: Date.now(),
      };
      page.byteSize = pageByteSize(page);
      return page;
    },
  };
}

/**
 * The Document/KeyValue/Stream builders differ only in field count, per-field maxBytes and (Stream)
 * push()'s field names.
 */
function createColumnarBuilder<K extends string>(keys: readonly K[], maxBytes: (key: K) => number) {
  const scratches = new Map<K, ColumnScratch>(keys.map((k) => [k, new ColumnScratch()]));
  const encoder = new TextEncoder();
  let rowCount = 0;

  return {
    push(values: Record<K, string | null>): void {
      const row = rowCount;
      for (const k of keys) {
        // biome-ignore lint/style/noNonNullAssertion: scratches is built from the same `keys`
        scratches.get(k)!.appendValue(values[k], row, encoder, maxBytes(k));
      }
      rowCount++;
    },
    finishColumns(): { columns: Record<K, TextColumnChunk>; byteSize: number } {
      const columns = {} as Record<K, TextColumnChunk>;
      let byteSize = 0;
      for (const k of keys) {
        // biome-ignore lint/style/noNonNullAssertion: scratches is built from the same `keys`
        const chunk = scratches.get(k)!.finish(rowCount, false);
        columns[k] = chunk;
        byteSize += chunkByteSize(chunk);
      }
      return { columns, byteSize };
    },
    rowCount: () => rowCount,
  };
}

export interface DocumentPageBuilder {
  /** `id`/`body` are each pre-serialized EJSON text (caller owns EJSON.stringify). */
  push(id: string, body: string): void;
  finish(position: PagePosition): DocumentPage;
}

export function createDocumentPageBuilder(opts?: { singleRow?: boolean }): DocumentPageBuilder {
  const maxBytes = opts?.singleRow ? SINGLE_ROW_MAX_BYTES : MAX_CELL_BYTES;
  const columnar = createColumnarBuilder(['ids', 'bodies'] as const, () => maxBytes);

  return {
    push(id, body) {
      columnar.push({ ids: id, bodies: body });
    },
    finish(position) {
      const { columns, byteSize } = columnar.finishColumns();
      return {
        kind: 'document',
        position,
        ids: columns.ids,
        bodies: columns.bodies,
        rowCount: columnar.rowCount(),
        byteSize,
        fetchedAt: Date.now(),
      };
    },
  };
}

export interface KeyValuePageBuilder {
  push(field: string, value: string): void;
  finish(position: PagePosition): KeyValuePage;
}

export function createKeyValuePageBuilder(opts: {
  redisType: KeyValuePage['redisType'];
  ttlMs: number | null;
  memoryBytes: number | null;
  singleRow?: boolean;
}): KeyValuePageBuilder {
  const valueMaxBytes = opts.singleRow ? SINGLE_ROW_MAX_BYTES : MAX_CELL_BYTES;
  const columnar = createColumnarBuilder(['fields', 'values'] as const, (k) =>
    k === 'values' ? valueMaxBytes : MAX_CELL_BYTES,
  );

  return {
    push(field, value) {
      columnar.push({ fields: field, values: value });
    },
    finish(position) {
      const { columns, byteSize } = columnar.finishColumns();
      return {
        kind: 'keyvalue',
        position,
        redisType: opts.redisType,
        ttlMs: opts.ttlMs,
        memoryBytes: opts.memoryBytes,
        fields: columns.fields,
        values: columns.values,
        rowCount: columnar.rowCount(),
        byteSize,
        fetchedAt: Date.now(),
      };
    },
  };
}

export interface StreamPageBuilder {
  push(row: {
    key: string | null;
    headers: string;
    attrs: string;
    timestamp: string | null;
    body: string | null;
  }): void;
  finish(position: PagePosition): StreamPage;
}

export function createStreamPageBuilder(opts: {
  visibilityTimeoutSeconds: number | null;
  maxReceiveCount?: number | null;
}): StreamPageBuilder {
  const columnar = createColumnarBuilder(
    ['keys', 'headers', 'attrs', 'timestamps', 'bodies'] as const,
    () => MAX_CELL_BYTES,
  );

  return {
    push(row) {
      columnar.push({
        keys: row.key,
        headers: row.headers,
        attrs: row.attrs,
        timestamps: row.timestamp,
        bodies: row.body,
      });
    },
    finish(position) {
      const { columns, byteSize } = columnar.finishColumns();
      return {
        kind: 'stream',
        position,
        keys: columns.keys,
        headers: columns.headers,
        attrs: columns.attrs,
        timestamps: columns.timestamps,
        bodies: columns.bodies,
        rowCount: columnar.rowCount(),
        byteSize,
        fetchedAt: Date.now(),
        visibilityTimeoutSeconds: opts.visibilityTimeoutSeconds,
        maxReceiveCount: opts.maxReceiveCount ?? null,
      };
    },
  };
}
