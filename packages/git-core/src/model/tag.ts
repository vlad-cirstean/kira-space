import type { RefRecord } from './ref.ts';

/**
 * Tests `objectType === "tag"`, never "has `annotation`", so it holds before a caller fills that
 * field.
 */
export function isAnnotated(ref: RefRecord): boolean {
  return ref.objectType === 'tag';
}

/**
 * The commit a tag ultimately points at: peeled for an annotated tag, the ref's own object id for a
 * lightweight one.
 */
export function tagTargetCommit(ref: RefRecord): string {
  return ref.peeledObjectId ?? ref.objectId;
}
