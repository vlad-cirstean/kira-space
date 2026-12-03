<script setup lang="ts">
import type { ApprovalItem } from '@shared/domain/approvals';
import { execPayloadSchema } from '@shared/domain/dbmcp';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { TONE_GLYPH, TONE_TEXT } from '@theme/lib/statusTone';
import ApprovalBox from '@workbench/approvals/ApprovalBox.vue';
import ApprovalCode from '@workbench/approvals/ApprovalCode.vue';
import ApprovalDetailItem from '@workbench/approvals/ApprovalDetailItem.vue';
import ApprovalDetails from '@workbench/approvals/ApprovalDetails.vue';
import { computed } from 'vue';
import ApiRequestView from './ApiRequestView.vue';
import ExecFields from './ExecFields.vue';
import ExecRawCommand from './ExecRawCommand.vue';
import ExecRawLines from './ExecRawLines.vue';
import { attachNotes, rawLines } from './execTokens';
import KeptVariablesPanel from './KeptVariablesPanel.vue';
import UserInputsPanel from './UserInputsPanel.vue';

// What the agent would run: the command as formatted lines when it is outside the supported subset (copy writes
// the agent's verbatim text; the notes a lexical match finds sit beneath), otherwise the command as typed fields (a note under the value it explains) with its
// raw line collapsed beneath and, for curl, the masked request, the fields it adds and the raw line beneath.
// A command whose view could not be built shows its raw line open.
const props = defineProps<{ item: ApprovalItem }>();

const payload = computed(() => execPayloadSchema.parse(props.item.payload));
const stage = computed(() => payload.value.stage);
// Each outside note goes on the raw line that holds its flag; `rest` is what no line can take.
const outsideNotes = computed(() => {
  const view = payload.value.view;
  if (!view) return { byLine: new Map(), rest: payload.value.notes };
  return attachNotes(rawLines(view.tokens), payload.value.notes);
});
const isCurl = computed(() => payload.value.request !== null);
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
      <div data-testid="exec-approval-raw">
        <ExecRawLines
          v-if="payload.view"
          :tokens="payload.view.tokens"
          :copy-text="payload.raw"
          :notes="outsideNotes.byLine"
          prefix="exec-approval"
        />
        <ApprovalCode v-else>{{ payload.raw }}</ApprovalCode>
      </div>
      <ApprovalDetails v-if="outsideNotes.rest.length">
        <ApprovalDetailItem
          :label="t('studio.dbMcp.approval.exec.notes.label')"
          testid="exec-approval-notes"
        >
          <p
            v-for="n in outsideNotes.rest"
            :key="n.flag"
            class="grid grid-cols-[auto_minmax(0,max-content)_1fr] items-start gap-x-2 text-kira-sm"
            :data-tone="n.tone"
          >
            <CodiconIcon
              :name="TONE_GLYPH[n.tone]"
              :size="12"
              class="mt-0.5"
              :class="n.tone === 'ok' ? 'text-ok' : TONE_TEXT[n.tone]"
            />
            <span class="font-data text-syntax-property">{{ n.flag }}</span>
            <span
              :class="
                n.tone === 'warn' || n.tone === 'error'
                  ? TONE_TEXT[n.tone]
                  : 'text-muted-foreground'
              "
              >{{
                n.text
              }}</span
            >
          </p>
        </ApprovalDetailItem>
      </ApprovalDetails>
    </ApprovalBox>
    <template v-else>
      <ApprovalBox v-if="stage && !isCurl" testid="exec-approval-box-command">
        <ExecFields
          v-if="stage.view"
          :fields="stage.view.fields"
          prefix="exec-approval"
          :effect="payload.effect"
        >
          <ExecRawCommand :view="stage.view" />
        </ExecFields>
        <ApprovalCode v-else data-testid="exec-approval-raw">{{ stage.raw }}</ApprovalCode>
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
        <ExecFields
          v-if="stage?.view?.fields.length"
          :fields="stage.view.fields"
          prefix="exec-approval"
          :effect="payload.effect"
        >
          <ExecRawCommand :view="stage.view" />
        </ExecFields>
        <ExecRawCommand v-else-if="stage?.view" :view="stage.view" />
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
