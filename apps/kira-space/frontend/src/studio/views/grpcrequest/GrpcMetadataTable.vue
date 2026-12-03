<script setup lang="ts">
import { metadataValueCompletions, WELL_KNOWN_REQUEST_METADATA } from '@kira/api-core';
import type { GrpcMetadataState } from '@shared/domain/grpc';
import { t } from '@theme/i18n';
import type { GrpcRequestTabRecord } from '../../../state/tabDomain';
import type { VariableSupport } from '../../api/state/variableCompletion';
import { patchGrpcRequestTabState } from '../../api/tabs';
import FieldRowsTable from '../shared/fields/FieldRowsTable.vue';

// Thin wrapper over FieldRowsTable, as RequestHeadersTable.vue; FieldRowsTable lives in views/shared/fields/, which both kinds may import.
const props = defineProps<{
  tab: GrpcRequestTabRecord;
  /** GrpcRequestView.vue's #toolbar-2 filter box, forwarded to FieldRowsTable. */
  filterQuery?: string;
  /** GrpcRequestView.vue's variableSupport(...), forwarded to the value cell. */
  variables?: VariableSupport;
  /** GrpcRequestView.vue's persisted description-column toggle. */
  showDescriptions?: boolean;
}>();

function blankMetadata(): GrpcMetadataState {
  return { name: '', value: '', enabled: true, description: '' };
}

function onUpdateRows(metadata: GrpcMetadataState[]): void {
  patchGrpcRequestTabState(props.tab.id, { metadata });
}
</script>

<template>
  <FieldRowsTable
    :rows="tab.state.metadata"
    :blank-row="blankMetadata"
    show-enabled
    :name-placeholder="t('studio.grpc.metadata.name.placeholder')"
    :value-placeholder="t('common.field.value.label')"
    testid-prefix="grpc-metadata"
    container-testid="grpc-metadata-table"
    :name-candidates="WELL_KNOWN_REQUEST_METADATA"
    :value-candidates-for="metadataValueCompletions"
    :value-variable-support="variables"
    :filter-query="filterQuery"
    :show-descriptions="showDescriptions"
    @update:rows="onUpdateRows"
  />
</template>
