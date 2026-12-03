import { pinia } from '../../../state/pinia';
import { useTabsStore } from '../../../state/tabs';
import { createImmediateMutator } from '../shared/immediateMutation';
import { useStreamViewStore } from './state';

// Mutate immediately, no staging. Ops use the `$`-prefixed sentinel fields that
// adapters/kafka/produce.go and adapters/sqs/mutate.go agree on.
const mutate = createImmediateMutator({
  // Thunk: this module evaluates before app.use(pinia).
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

// `messageId` mirrors adapters/sqs/mutate.go ID_FIELD: the row `key` column (the SQS MessageId).
export async function deleteSqsMessage(tabId: string, messageId: string): Promise<void> {
  await mutate(tabId, [{ kind: 'delete', key: { messageId } }]);
}
