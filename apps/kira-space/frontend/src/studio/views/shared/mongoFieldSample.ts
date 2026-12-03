// Candidate lists for DocumentView.vue's filter/sort boxes plus a connection-scoped field-name sample for the Mongo console (no page there).
// Lives here because biome.json forbids views/console/** importing views/documents/**. A SAMPLE, not a schema: nothing when nothing is loaded.

import type { Completion } from '@workbench/editor/fieldCompletion';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { rowKey } from '../../project/state/tree';
import { MONGO_QUERY_OPERATORS, MONGO_VALUE_CONSTRUCTORS } from './mongoVocabulary';

// Mirrors engine/adapters/mongo/literal.ts's bare-identifier rule: other fields must be quoted to parse as a document key.
const BARE_SAFE_RE = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

// The trailing ": " is where an insertion usefully exceeds its label: a document is always `key: value`.
function fieldInsertion(name: string): string {
  return BARE_SAFE_RE.test(name) ? `${name}: ` : `'${name.replace(/'/g, "\\'")}': `;
}

function fieldCompletions(fieldNames: readonly string[]): Completion[] {
  return fieldNames.map((name) => ({
    label: name,
    insert: fieldInsertion(name),
    detail: 'field',
    icon: 'symbol-field',
  }));
}

/** `fieldNames` includes `_id` at the caller's discretion: filterCandidates prepends it, since it is always returned regardless
 * of projection and so no real projection choice (right for the projection picker, wrong for a filter box). */
export function mongoFilterCandidates(fieldNames: readonly string[]): Completion[] {
  const operators = MONGO_QUERY_OPERATORS.map((label) => ({
    label,
    detail: 'operator',
    icon: 'symbol-operator',
  }));
  // BSON constructors go only where a value goes, never in the sort box.
  const constructors = MONGO_VALUE_CONSTRUCTORS.map((c) => ({
    label: c.name,
    insert: c.insert,
    caretOffsetFromEnd: c.caretOffsetFromEnd,
    detail: 'constructor',
    icon: 'symbol-constructor',
  }));
  return [...fieldCompletions(fieldNames), ...operators, ...constructors];
}

// Bare field names only: a sort document has no use for operators.
export function mongoSortCandidates(fieldNames: readonly string[]): Completion[] {
  return fieldCompletions(fieldNames);
}

export const useMongoFieldSampleStore = defineStore('mongoFieldSample', () => {
  // Field names any tab of a collection has loaded, keyed by connectionId + collection tree path via `rowKey` so the shape agrees
  // with tree state. A named property, not toRefs: dynamic keys.
  const byCollection = reactive<Record<string, string[]>>({});

  /** Pushed by DocumentView.vue when its loaded page changes, never pulled by a CompletionSource: the language layer receives data, never fetches. */
  function registerMongoFieldSample(
    connectionId: string,
    collectionPath: string,
    fieldNames: readonly string[],
  ): void {
    byCollection[rowKey(connectionId, collectionPath)] = [...fieldNames];
  }

  /** Returns [] when nothing is loaded: an honest degradation, not an error. */
  function mongoFieldNamesFor(connectionId: string, collectionPath: string): readonly string[] {
    return byCollection[rowKey(connectionId, collectionPath)] ?? [];
  }

  return { byCollection, registerMongoFieldSample, mongoFieldNamesFor };
});
