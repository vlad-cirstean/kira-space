<script setup lang="ts">
import { t } from '@theme/i18n';
import ApprovalBox from '@workbench/approvals/ApprovalBox.vue';
import ApprovalDetailItem from '@workbench/approvals/ApprovalDetailItem.vue';
import ApprovalDetails from '@workbench/approvals/ApprovalDetails.vue';

// The jq select and the kept names a run_query or exec call carries, as the user approves them.
defineProps<{
  select?: string;
  keeps?: readonly string[];
  testidPrefix: string;
}>();
</script>

<template>
  <ApprovalBox v-if="select || keeps?.length" :testid="`${testidPrefix}-approval-box-select`">
    <ApprovalDetails>
      <ApprovalDetailItem
        v-if="keeps?.length"
        :label="t('studio.dbMcp.approval.filter.keep.label')"
        :testid="`${testidPrefix}-approval-keeps`"
      >
        <span class="font-data">{{ keeps.join(', ') }}</span>
      </ApprovalDetailItem>
      <ApprovalDetailItem
        v-if="select"
        :label="t('studio.dbMcp.approval.filter.select.label')"
        :testid="`${testidPrefix}-approval-select`"
      >
        <span class="font-data">{{ select }}</span>
      </ApprovalDetailItem>
    </ApprovalDetails>
  </ApprovalBox>
</template>
