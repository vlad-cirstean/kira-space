import { assert } from '../lib/assert.ts';
import { growUint32 } from '../lib/typed.ts';

/** Rough retained-heap estimate: 2 bytes per UTF-16 char in V8 plus fixed object overhead. */
const STRING_OVERHEAD_BYTES = 24;

function estimateStringBytes(value: string): number {
  return STRING_OVERHEAD_BYTES + value.length * 2;
}

/** `intern` is idempotent: the same value returns the same id, in first-seen order. */
export class StringInterner {
  readonly #idOf = new Map<string, number>();
  readonly #values: string[] = [];
  #byteLength = 0;

  intern(value: string): number {
    const existing = this.#idOf.get(value);
    if (existing !== undefined) return existing;
    const id = this.#values.length;
    this.#idOf.set(value, id);
    this.#values.push(value);
    this.#byteLength += estimateStringBytes(value);
    return id;
  }

  get(id: number): string {
    const value = this.#values[id];
    assert(value !== undefined, `StringInterner.get(${id}): no such id`);
    return value;
  }

  /** The backing array (index is id), valid until the next `intern()`; never held across await. */
  values(): readonly string[] {
    return this.#values;
  }

  get size(): number {
    return this.#values.length;
  }

  /** Estimated retained bytes across every distinct interned string. */
  get byteLength(): number {
    return this.#byteLength;
  }

  /** Strings interned since id `base`, in id order: the dictionary delta a packed chunk carries. */
  valuesFrom(base: number): readonly string[] {
    assert(
      base >= 0 && base <= this.#values.length,
      `StringInterner.valuesFrom(${base}): out of range for ${this.#values.length} strings`,
    );
    return this.#values.slice(base);
  }

  clear(): void {
    this.#idOf.clear();
    this.#values.length = 0;
    this.#byteLength = 0;
  }
}

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder('utf-8', { fatal: false });

function growBuffer(current: Uint8Array<ArrayBuffer>, minLength: number): Uint8Array<ArrayBuffer> {
  let capacity = current.length === 0 ? 1024 : current.length;
  while (capacity < minLength) capacity *= 2;
  const grown = new Uint8Array(capacity);
  grown.set(current);
  return grown;
}

/** UTF-8 subject bytes plus start offsets: subject `i` is `bytes[offsets[i] .. offsets[i+1])`. */
export class SubjectBuffer {
  #bytes = new Uint8Array(0);
  #byteLength = 0;
  // offsets[count] is the current end, one entry past count.
  #offsets = new Uint32Array(1);
  #count = 0;

  append(subject: string): number {
    const index = this.#count;
    const encoded = textEncoder.encode(subject);
    const start = this.#byteLength;
    const end = start + encoded.length;

    if (end > this.#bytes.length) this.#bytes = growBuffer(this.#bytes, end);
    this.#bytes.set(encoded, start);
    this.#byteLength = end;

    if (this.#count + 1 >= this.#offsets.length) {
      this.#offsets = growUint32(this.#offsets, this.#count + 2);
    }
    this.#offsets[this.#count + 1] = end;
    this.#count++;
    return index;
  }

  at(index: number): string {
    assert(
      index >= 0 && index < this.#count,
      `SubjectBuffer.at(${index}): only ${this.#count} subjects appended`,
    );
    const start = this.#offsets[index];
    const end = this.#offsets[index + 1];
    assert(start !== undefined && end !== undefined, 'unreachable: offsets sized to count + 1');
    return textDecoder.decode(this.#bytes.subarray(start, end));
  }

  get count(): number {
    return this.#count;
  }

  /** Actual allocated bytes: the encoded-subject buffer plus the offset index. */
  get byteLength(): number {
    return this.#bytes.byteLength + this.#offsets.byteLength;
  }

  /** Bytes and rebased offsets for rows `[from, to)` as one slice; `bytes` is a live view. */
  rangeBytes(
    from: number,
    to: number,
  ): { readonly bytes: Uint8Array; readonly offsets: Uint32Array } {
    assert(
      from >= 0 && to <= this.#count && from <= to,
      `SubjectBuffer.rangeBytes(${from}, ${to}): out of range (${this.#count} entries)`,
    );
    const start = this.#offsets[from] as number;
    const end = this.#offsets[to] as number;
    // The whole-range case (`from === 0`) needs no rebase: offsets already start at 0.
    if (start === 0) {
      return {
        bytes: this.#bytes.subarray(start, end),
        offsets: this.#offsets.subarray(from, to + 1),
      };
    }
    const offsets = new Uint32Array(to - from + 1);
    for (let i = 0; i <= to - from; i++) {
      offsets[i] = (this.#offsets[from + i] as number) - start;
    }
    return { bytes: this.#bytes.subarray(start, end), offsets };
  }

  clear(): void {
    this.#bytes = new Uint8Array(0);
    this.#byteLength = 0;
    this.#offsets = new Uint32Array(1);
    this.#count = 0;
  }
}
