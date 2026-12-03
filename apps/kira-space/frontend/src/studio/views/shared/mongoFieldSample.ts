// Candidate lists for DocumentView.vue's filter/sort boxes, plus field-name sampling for the Mongo console. The
// console has no page, so `registerMongoFieldSample`/`mongoFieldNamesFor` is a connection-scoped store
// DocumentView.vue pushes into, keyed by (connectionId, collectionPath), never tabId. Lives here because biome.json
// forbids views/console/** importing views/documents/**.
//
// A SAMPLE, not a schema: offers what has been seen, nothing when nothing is loaded, never cached server-side.

import type { Completion } from '@workbench/editor/fieldCompletion';
import { defineStore } from 'pinia';
import { reactive } from 'vue';
import { rowKey } from '../../project/state/tree';
import { MONGO_QUERY_OPERATORS, MONGO_VALUE_CONSTRUCTORS } from './mongoVocabulary';

// Mirrors engine/adapters/mongo/literal.ts's bare-identifier tokenizer rule: a field outside it must
// be quoted to parse as a filter/sort-document key.
const BARE_SAFE_RE = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

// The trailing ": " is the one place an insertion usefully exceeds its label — a filter/sort
// document is always `key: value`.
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

/** `fieldNames` excludes/includes `_id` at the caller's discretion: DocumentView.vue's
 *  filterCandidates prepends it (always returned regardless of projection, so never a real
 *  projection choice: right for the projection picker, wrong for a filter box). */
export function mongoFilterCandidates(fieldNames: readonly string[]): Completion[] {
  const operators = MONGO_QUERY_OPERATORS.map((label) => ({
    label,
    detail: 'operator',
    icon: 'symbol-operator',
  }));
  // The six BSON constructors, only where a value goes — never offered for the sort
  // box below (mongoSortCandidates), which has no use for one.
  const constructors = MONGO_VALUE_CONSTRUCTORS.map((c) => ({
    label: c.name,
    insert: c.insert,
    caretOffsetFromEnd: c.caretOffsetFromEnd,
    detail: 'constructor',
    icon: 'symbol-constructor',
  }));
  return [...fieldCompletions(fieldNames), ...operators, ...constructors];
}

// The sort box's own key: value grammar (DocumentView.vue's parseSortText) supplies the rest —
// bare field names only, no operators (a sort document has no use for one).
export function mongoSortCandidates(fieldNames: readonly string[]): Completion[] {
  return fieldCompletions(fieldNames);
}

export const useMongoFieldSampleStore = defineStore('mongoFieldSample', () => {
  // connectionId + collection tree path -> every field name any tab for that collection has loaded. `rowKey` is
  // reused so the key shape cannot disagree with tree state. A named property, not toRefs: a Record with dynamic
  // keys.
  const byCollection = reactive<Record<string, string[]>>({});

  /** Called by DocumentView.vue whenever its own loaded page changes — never by a CompletionSource,
   * mirroring the language layer's own "receives data, never fetches" rule: this is a
   *  push from a view that already has the data, not a pull that could trigger one. */
  function registerMongoFieldSample(
    connectionId: string,
    collectionPath: string,
    fieldNames: readonly string[],
  ): void {
    byCollection[rowKey(connectionId, collectionPath)] = [...fieldNames];
  }

  /** A plain property lookup — [] when nothing has been loaded yet, the honest degradation D8 names
   *  rather than an error. */
  function mongoFieldNamesFor(connectionId: string, collectionPath: string): readonly string[] {
    return byCollection[rowKey(connectionId, collectionPath)] ?? [];
  }

  return { byCollection, registerMongoFieldSample, mongoFieldNamesFor };
});
