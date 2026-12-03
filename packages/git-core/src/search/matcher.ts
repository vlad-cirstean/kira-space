/**
 * The one predicate every half of search runs (loaded-row scan, streamed git tail, mock bridge), so
 * the field-OR-plus-sha-prefix semantics has one implementation.
 */

import type { RefRecord } from '../model/ref.ts';
import type { CommitStore } from '../store/commitStore.ts';
import type { CompiledQuery } from './query.ts';

/**
 * What `matchRef` reads off a ref: `RefRecord` and git-ipc's `RefRow` satisfy it structurally, so
 * `state/search.ts` needs no adapter.
 */
export type MatchableRef = Pick<RefRecord, 'shortName' | 'annotation'>;

/**
 * What a hit matched on; the dropdown labels hits with it, so body-only hits are not a mystery row.
 */
export type SearchField =
  | 'subject'
  | 'body'
  | 'authorName'
  | 'authorEmail'
  | 'committerName'
  | 'committerEmail'
  | 'sha'
  | 'refName'
  | 'tagAnnotation'
  // A ref's PR number or title, client-side only: the wire's SearchMatchField union is
  // commits-only.
  | 'changeRequestNumber'
  | 'changeRequestTitle';

/**
 * Every field a commit is searched on; `body` is `""` for a loaded row (no bodies in the column
 * store), only the streamed tail supplies one.
 */
export interface CommitFields {
  readonly sha: string;
  readonly subject: string;
  readonly body: string;
  readonly authorName: string;
  readonly authorEmail: string;
  readonly committerName: string;
  readonly committerEmail: string;
}

const NO_FIELDS: readonly SearchField[] = Object.freeze([]);

/**
 * A straight OR over seven tests; `git log --grep --author`'s AND across categories is ruled out.
 */
export function matchCommitFields(
  fields: CommitFields,
  query: Extract<CompiledQuery, { kind: 'ok' }>,
): readonly SearchField[] {
  const hits: SearchField[] = [];
  if (query.pattern.test(fields.subject)) hits.push('subject');
  if (fields.body.length > 0 && query.pattern.test(fields.body)) hits.push('body');
  if (query.pattern.test(fields.authorName)) hits.push('authorName');
  if (query.pattern.test(fields.authorEmail)) hits.push('authorEmail');
  if (query.pattern.test(fields.committerName)) hits.push('committerName');
  if (query.pattern.test(fields.committerEmail)) hits.push('committerEmail');
  if (query.shaPrefix !== null && fields.sha.toLowerCase().startsWith(query.shaPrefix)) {
    hits.push('sha');
  }
  return hits.length === 0 ? NO_FIELDS : hits;
}

export interface LoadedScanOptions {
  /** Hits collected before the scan stops adding; `total` keeps counting. */
  readonly limit: number;
  /** the 120 ms client-side ceiling, checked every 1,024 rows (hard part 4). */
  readonly budgetMs: number;
}

export interface LoadedScanResult {
  readonly hits: readonly { readonly row: number; readonly fields: readonly SearchField[] }[];
  readonly total: number;
  readonly truncated: boolean;
  /** `false` ⇒ the time box fired before the scan reached `scannedRows === store.rowCount`. */
  readonly complete: boolean;
  readonly scannedRows: number;
}

/**
 * Bytes per row of `prefixBytes` plus the trailing half-nibble of an odd-length hex prefix; `null`
 * without a sha-prefix arm.
 */
interface PrefixMatcher {
  readonly bytes: Uint8Array;
  readonly oddNibble: number | undefined;
}

function compilePrefixMatcher(shaPrefix: string | null): PrefixMatcher | null {
  if (shaPrefix === null) return null;
  const fullBytes = shaPrefix.length >> 1;
  const bytes = new Uint8Array(fullBytes);
  for (let i = 0; i < fullBytes; i++) {
    bytes[i] = Number.parseInt(shaPrefix.slice(i * 2, i * 2 + 2), 16);
  }
  const oddNibble =
    shaPrefix.length % 2 === 1
      ? Number.parseInt(shaPrefix[shaPrefix.length - 1] as string, 16)
      : undefined;
  return { bytes, oddNibble };
}

function matchesPrefix(matcher: PrefixMatcher, shas: Uint8Array, rowStart: number): boolean {
  const { bytes, oddNibble } = matcher;
  for (let i = 0; i < bytes.length; i++) {
    if (shas[rowStart + i] !== bytes[i]) return false;
  }
  if (oddNibble === undefined) return true;
  const nextByte = shas[rowStart + bytes.length] as number;
  return nextByte >> 4 === oddNibble;
}

const rowDecoder = new TextDecoder('utf-8', { fatal: false });

/** `body` is always `""` here, so a body-only match comes only from the streamed tail. */
function matchLoadedRow(
  row: number,
  matchedIds: ReadonlySet<number>,
  authorNameIds: Uint32Array,
  authorEmailIds: Uint32Array,
  committerNameIds: Uint32Array,
  committerEmailIds: Uint32Array,
  shas: Uint8Array,
  shaWidthBytes: number,
  prefixMatcher: PrefixMatcher | null,
  subjects: Uint8Array,
  offsets: Uint32Array,
  query: Extract<CompiledQuery, { kind: 'ok' }>,
): readonly SearchField[] {
  const hits: SearchField[] = [];
  if (matchedIds.has(authorNameIds[row] as number)) hits.push('authorName');
  if (matchedIds.has(authorEmailIds[row] as number)) hits.push('authorEmail');
  if (matchedIds.has(committerNameIds[row] as number)) hits.push('committerName');
  if (matchedIds.has(committerEmailIds[row] as number)) hits.push('committerEmail');
  if (prefixMatcher !== null && matchesPrefix(prefixMatcher, shas, row * shaWidthBytes)) {
    hits.push('sha');
  }
  const start = offsets[row] as number;
  const end = offsets[row + 1] as number;
  if (query.pattern.test(rowDecoder.decode(subjects.subarray(start, end)))) hits.push('subject');
  return hits.length === 0 ? NO_FIELDS : hits;
}

/**
 * Column views are valid only until the store's next `append*`; this acquires them once and never
 * awaits.
 */
export function searchLoadedCommits(
  store: CommitStore,
  query: Extract<CompiledQuery, { kind: 'ok' }>,
  opts: LoadedScanOptions,
): LoadedScanResult {
  const rows = store.rowCount;
  const dict = store.internedStrings();
  const matchedIds = new Set<number>();
  for (let id = 0; id < dict.length; id++) {
    if (query.pattern.test(dict[id] as string)) matchedIds.add(id);
  }
  const [authorNameIds, authorEmailIds, committerNameIds, committerEmailIds] =
    store.identityColumns();
  const shas = store.shaBytes();
  const shaWidthBytes = store.shaWidthBytes;
  const subjects = store.subjectBytes();
  const offsets = store.subjectOffsets();
  const prefixMatcher = compilePrefixMatcher(query.shaPrefix);
  const deadline = performance.now() + opts.budgetMs;
  const hits: { row: number; fields: readonly SearchField[] }[] = [];
  let total = 0;
  let row = 0;
  for (; row < rows; row++) {
    // Time box on a power-of-two row boundary so the check is not the cost.
    if ((row & 1023) === 0 && performance.now() > deadline) break;
    const fields = matchLoadedRow(
      row,
      matchedIds,
      authorNameIds,
      authorEmailIds,
      committerNameIds,
      committerEmailIds,
      shas,
      shaWidthBytes,
      prefixMatcher,
      subjects,
      offsets,
      query,
    );
    if (fields.length === 0) continue;
    total++;
    if (hits.length < opts.limit) hits.push({ row, fields });
  }
  return {
    hits,
    total,
    truncated: total > hits.length,
    complete: row >= rows,
    scannedRows: row,
  };
}

/**
 * `shortName` first, then an annotated tag's message, never a lightweight tag's borrowed commit
 * subject.
 */
export function matchRef(
  ref: MatchableRef,
  query: Extract<CompiledQuery, { kind: 'ok' }>,
  pr?: { readonly number: number; readonly title: string },
): readonly SearchField[] {
  const hits: SearchField[] = [];
  if (query.pattern.test(ref.shortName)) hits.push('refName');
  const annotation = ref.annotation;
  if (
    annotation !== undefined &&
    (query.pattern.test(annotation.subject) ||
      (annotation.body.length > 0 && query.pattern.test(annotation.body)))
  ) {
    hits.push('tagAnnotation');
  }
  if (pr !== undefined) {
    const n = String(pr.number);
    if (query.pattern.test(n) || query.pattern.test(`#${n}`)) hits.push('changeRequestNumber');
    if (query.pattern.test(pr.title)) hits.push('changeRequestTitle');
  }
  return hits.length === 0 ? NO_FIELDS : hits;
}
