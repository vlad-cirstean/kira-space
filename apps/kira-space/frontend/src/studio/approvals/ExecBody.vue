<script setup lang="ts">
import type { ApprovalItem } from '@shared/domain/approvals';
import { execPayloadSchema } from '@shared/domain/dbmcp';
import { t } from '@theme/i18n';
import ApprovalBox from '@workbench/approvals/ApprovalBox.vue';
import ApprovalCode from '@workbench/approvals/ApprovalCode.vue';
import ApprovalDetailItem from '@workbench/approvals/ApprovalDetailItem.vue';
import ApprovalDetails from '@workbench/approvals/ApprovalDetails.vue';
import { computed } from 'vue';
import ApiRequestView from './ApiRequestView.vue';
import ExecCommandView from './ExecCommandView.vue';
import ExecRawCommand from './ExecRawCommand.vue';
import KeptVariablesPanel from './KeptVariablesPanel.vue';
import UserInputsPanel from './UserInputsPanel.vue';

// What the agent would run: the command text when it is outside the supported subset (with the notes a
// lexical match finds), otherwise the stage's rendered facts, the formatted command with its raw line
// collapsed beneath and, for curl, the masked request. A command whose view could not be built shows its
// raw line open.
const props = defineProps<{ item: ApprovalItem }>();

const payload = computed(() => execPayloadSchema.parse(props.item.payload));
const stages = computed(() => payload.value.stages.flat());
const keptRows = computed(() => (payload.value.request?.kept ?? []).filter((u) => !u.pending));
const pairName = (field: 'header' | 'query' | 'form', index: number): string => {
  const r = payload.value.request;
  if (field === 'header') return r?.headers[index]?.name ?? '';
  if (field === 'query') return r?.query[index]?.name ?? '';
  return r?.body?.form?.[index]?.name ?? '';
};
</script>

<template>
  <div class="flex flex-col gap-2" data-testid="exec-approval-body">
    <ApprovalBox v-if="payload.outside" testid="exec-approval-box-raw">
      <ApprovalDetails>
        <ApprovalDetailItem :label="t('common.field.command.label')" testid="exec-approval-raw">
          <ApprovalCode>{{ payload.raw }}</ApprovalCode>
        </ApprovalDetailItem>
        <ApprovalDetailItem
          v-if="payload.notes.length"
          :label="t('studio.dbMcp.approval.exec.notes.label')"
          testid="exec-approval-notes"
        >
          <p
            v-for="n in payload.notes"
            :key="n.flag"
            class="grid grid-cols-[minmax(0,max-content)_1fr] gap-x-3 text-kira-sm"
          >
            <span class="font-data text-syntax-property">{{ n.flag }}</span>
            <span class="text-muted-foreground">{{ n.text }}</span>
          </p>
        </ApprovalDetailItem>
      </ApprovalDetails>
    </ApprovalBox>
    <template v-else>
      <ApprovalBox v-for="(stage, i) in stages" :key="i" testid="exec-approval-box-stage">
        <ApprovalDetails>
          <ApprovalDetailItem :label="stage.binary" testid="exec-approval-summary">
            {{ stage.summary }}
          </ApprovalDetailItem>
          <ApprovalDetailItem
            v-for="d in stage.details"
            :key="d.label"
            :label="d.label"
            testid="exec-approval-detail"
          >
            {{ d.value }}
          </ApprovalDetailItem>
          <ApprovalDetailItem
            v-if="stage.view && stage.binary !== 'curl'"
            :label="t('common.field.command.label')"
            testid="exec-approval-command-row"
          >
            <ExecCommandView :view="stage.view" layout="lines" testid="exec-approval-command" />
          </ApprovalDetailItem>
          <ApprovalDetailItem
            v-else-if="!stage.view && stage.raw"
            :label="t('common.field.command.label')"
            testid="exec-approval-raw"
          >
            <ApprovalCode>{{ stage.raw }}</ApprovalCode>
          </ApprovalDetailItem>
        </ApprovalDetails>
        <ExecRawCommand v-if="stage.view" :view="stage.view" />
      </ApprovalBox>
      <ApprovalBox v-if="keptRows.length" testid="exec-approval-box-kept">
        <KeptVariablesPanel :uses="keptRows" :pair-name="pairName" testid-prefix="exec-approval" />
      </ApprovalBox>
      <ApprovalBox v-if="payload.request" testid="exec-approval-box-request">
        <ApiRequestView
          :method="payload.request.method"
          :url="payload.request.url"
          :headers="payload.request.headers"
          :body="payload.request.body"
          :variables="payload.request.variables"
          :kept="payload.request.kept"
        />
      </ApprovalBox>
      <ApprovalBox v-if="payload.request?.inputs.length" testid="exec-approval-box-inputs">
        <UserInputsPanel :item-id="item.id" :inputs="payload.request.inputs" />
      </ApprovalBox>
      <ApprovalBox v-if="payload.select || payload.keeps?.length" testid="exec-approval-box-select">
        <ApprovalDetails>
          <ApprovalDetailItem
            v-if="payload.keeps?.length"
            :label="t('studio.dbMcp.approval.exec.keep.label')"
            testid="exec-approval-keeps"
          >
            <span class="font-data">{{ payload.keeps.join(', ') }}</span>
          </ApprovalDetailItem>
          <ApprovalDetailItem
            v-if="payload.select"
            :label="t('studio.dbMcp.approval.exec.select.label')"
            testid="exec-approval-select"
          >
            <span class="font-data">{{ payload.select }}</span>
          </ApprovalDetailItem>
        </ApprovalDetails>
      </ApprovalBox>
    </template>
  </div>
</template>
