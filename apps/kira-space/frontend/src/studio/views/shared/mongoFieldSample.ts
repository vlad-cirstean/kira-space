// Filter/sort candidate lists and a connection-scoped field-name sample for the Mongo console. Here
// since biome.json forbids views/console importing views/documents. A sample, not a schema.

import type { Completion } from '@workbench/editor/fieldCompletion';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { rowKey } from '../../project/state/tree';
import { MONGO_QUERY_OPERATORS, MONGO_VALUE_CONSTRUCTORS } from './mongoVocabulary';

// Same bare-identifier rule as the Mongo literal parser; other fields must be quoted.
const BARE_SAFE_RE = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

// The trailing ": " is where an insertion exceeds its label: a document is `key: value`.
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

/**
 * `fieldNames` leaves out `_id`: filterCandidates prepends it, but a projection picker must not
 * offer it.
 */
export function mongoFilterCandidates(fieldNames: readonly string[]): Completion[] {
  const operators = MONGO_QUERY_OPERATORS.map((label) => ({
    label,
    detail: 'operator',
    icon: 'symbol-operator',
  }));
  // BSON constructors go only where a value goes.
  const constructors = MONGO_VALUE_CONSTRUCTORS.map((c) => ({
    label: c.name,
    insert: c.insert,
    caretOffsetFromEnd: c.caretOffsetFromEnd,
    detail: 'constructor',
    icon: 'symbol-constructor',
  }));
  return [...fieldCompletions(fieldNames), ...operators, ...constructors];
}

// Bare field names only; a sort document takes no operators.
export function mongoSortCandidates(fieldNames: readonly string[]): Completion[] {
  return fieldCompletions(fieldNames);
}

export const useMongoFieldSampleStore = defineStore('mongoFieldSample', () => {
  // Field names any tab of a collection loaded, keyed by `rowKey` to match tree state. A named
  // property, not toRefs: dynamic keys.
  const byCollection = reactive<Record<string, string[]>>({});

  /** Pushed by DocumentView.vue on page change; the language layer receives data, never fetches. */
  function registerMongoFieldSample(
    connectionId: string,
    collectionPath: string,
    fieldNames: readonly string[],
  ): void {
    byCollection[rowKey(connectionId, collectionPath)] = [...fieldNames];
  }

  /** Returns [] when nothing is loaded. */
  function mongoFieldNamesFor(connectionId: string, collectionPath: string): readonly string[] {
    return byCollection[rowKey(connectionId, collectionPath)] ?? [];
  }

  return { byCollection, registerMongoFieldSample, mongoFieldNamesFor };
});
