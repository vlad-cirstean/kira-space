import { pinia } from '../../../state/pinia';
import { useTabsStore } from '../../../state/tabs';
import { createImmediateMutator } from '../shared/immediateMutation';
import { useStreamViewStore } from './state';

// Mutate immediately, no staging (as documents/mutations.ts). Ops use the `$`-prefixed sentinel fields that kafka/produce.ts and sqs/mutate.ts agree on.
// `findTab` is a thunk: this module evaluates before `app.use(pinia)` (see documents/mutations.ts).
const mutate = createImmediateMutator({
  findTab: (tabId: string) => useTabsStore().findStreamTab(tabId),
  reload: (tabId: string) => useStreamViewStore(pinia).reload(tabId),
  isStale: (tabId: string) => useStreamViewStore(pinia).isStale(tabId),
});

export async function produceKafkaMessage(
  tabId: string,
  fields: { key: string | null; body: string; headers: string | null },
): Promise<void> {
  const values: Record<string, string | null> = { $key: fields.key, $body: fields.body };
  if (fields.headers !== null) values.$headers = fields.headers;
  await mutate(tabId, [{ kind: 'insert', values }]);
}

export async function sendSqsMessage(
  tabId: string,
  body: string,
  headers: string | null,
): Promise<void> {
  const values: Record<string, string | null> = { $body: body };
  if (headers !== null) values.$headers = headers;
  await mutate(tabId, [{ kind: 'insert', values }]);
}

// `messageId` mirrors sqs/mutate.ts's ID_FIELD — the row's own `key` column, which read.ts
// already sets to the SQS MessageId, echoed straight back.
export async function deleteSqsMessage(tabId: string, messageId: string): Promise<void> {
  await mutate(tabId, [{ kind: 'delete', key: { messageId } }]);
}
