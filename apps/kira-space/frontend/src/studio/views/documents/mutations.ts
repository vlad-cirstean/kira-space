import { pinia } from '../../../state/pinia';
import { useTabsStore } from '../../../state/tabs';
import { createImmediateMutator } from '../shared/immediateMutation';
import { useDocumentViewStore } from './state';

// Documents mutate immediately: no staged plan or preview.
// `findTab` is a thunk because this module evaluates before `app.use(pinia)` (main.ts import chain); the store resolves only post-mount.
const mutate = createImmediateMutator({
  findTab: (tabId: string) => useTabsStore().findDocumentTab(tabId),
  reload: (tabId: string) => useDocumentViewStore(pinia).reload(tabId),
  isStale: (tabId: string) => useDocumentViewStore(pinia).isStale(tabId),
});

/** Resolves false when the document changed since load and the user declined to overwrite. */
export async function saveDocumentEdit(
  tabId: string,
  id: string,
  newBodyEjson: string,
  loadedBody: string,
): Promise<boolean> {
  // The '$document' sentinel expresses a whole-document replace through the relational MutationRowOp, not a wider shared schema.
  // `expect.$document` is the body as loaded, so the engine refuses a replace over a changed one.
  const replace = {
    kind: 'update',
    key: { _id: id },
    changes: { $document: newBodyEjson },
  } as const;
  return mutate(tabId, [{ ...replace, expect: { $document: loadedBody } }], undefined, {
    ops: [replace],
  });
}

export async function saveNewDocument(tabId: string, bodyEjson: string): Promise<void> {
  // Same '$document' sentinel on the insert variant (mongo/mutate.ts insertOne): no `key`, the server assigns `_id` when the body omits it.
  await mutate(tabId, [{ kind: 'insert', values: { $document: bodyEjson } }]);
}

export async function deleteDocument(tabId: string, id: string): Promise<void> {
  await mutate(tabId, [{ kind: 'delete', key: { _id: id } }]);
}
