import type { Binding } from '@shared/domain/environments';
import { useEnvironmentsStore } from '@workbench/environments/store';
import { computed } from 'vue';
import { selectBinding, useRequestEnvironment } from '../../../api/state/effectiveForSend';
import { useConnectionsStore } from '../../../state/connections';
import { useRunState } from '../../../state/runState';
import { useTabIncognitoStore } from '../../../state/tabIncognito';

// ViewChrome/ViewHeader/RunState block shared by HttpRequestView.vue and GrpcRequestView.vue.

export function useRequestChrome(
  tab: () => {
    id: string;
    connectionId: string | null;
    state: { itemId: string | null; environment: Binding };
  },
) {
  const environmentsStore = useEnvironmentsStore();
  const request = useRequestEnvironment(() => ({
    id: tab().id,
    itemId: tab().state.itemId,
    environment: tab().state.environment,
  }));
  const connectionsStore = useConnectionsStore();
  const tabIncognitoStore = useTabIncognitoStore();

  const envColor = computed(() => environmentsStore.colorFor(request.binding.value, tab().id));
  const connRecord = computed(() => connectionsStore.connectionRecord(tab().connectionId));
  const railColor = computed(() =>
    envColor.value !== undefined
      ? envColor.value
      : connRecord.value
        ? (connRecord.value.color ?? null)
        : undefined,
  );
  const runState = useRunState(() => tab().id);

  const incognito = computed(() => tabIncognitoStore.isIncognito(tab().id));
  function toggleIncognito(): void {
    tabIncognitoStore.setIncognito(tab().id, !incognito.value);
  }
  return {
    envColor,
    connRecord,
    railColor,
    runState,
    incognito,
    toggleIncognito,
    envId: request.environmentId,
    collectionId: request.collectionId,
    binding: request.binding,
    effective: request.rows,
    selectBinding: (binding: Binding) =>
      selectBinding(tab().id, request.collectionId.value, binding),
  };
}
