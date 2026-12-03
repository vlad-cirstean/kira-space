<script setup lang="ts">
import type { ApprovalItem } from '@shared/domain/approvals';
import { dbExemptionPayloadSchema } from '@shared/domain/dbmcp';
import ApprovalBox from '@workbench/approvals/ApprovalBox.vue';
import { computed } from 'vue';
import DbRequestView from './DbRequestView.vue';
import FilterBox from './FilterBox.vue';
import KeptVariablesPanel from './KeptVariablesPanel.vue';

const props = defineProps<{ item: ApprovalItem }>();

const payload = computed(() => dbExemptionPayloadSchema.parse(props.item.payload));
</script>

<template>
  <div class="flex flex-col gap-2">
    <ApprovalBox v-if="payload.kept.length" testid="db-approval-box-kept">
      <KeptVariablesPanel :uses="payload.kept" :pair-name="() => ''" testid-prefix="db-approval" />
    </ApprovalBox>
    <ApprovalBox testid="db-approval-box-statement">
      <DbRequestView
        :kind="item.target.kind"
        :statement="payload.statement"
        :kept="payload.kept"
        :params="payload.params"
        :placeholders="payload.placeholders"
        statement-testid="db-mcp-exemption-body"
      />
    </ApprovalBox>
    <FilterBox :select="payload.select" :keeps="payload.keeps" testid-prefix="db" />
  </div>
</template>
