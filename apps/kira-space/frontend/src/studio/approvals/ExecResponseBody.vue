<script setup lang="ts">
import type { ApprovalItem } from '@shared/domain/approvals';
import { execResponsePayloadSchema } from '@shared/domain/dbmcp';
import { FieldError } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import ApprovalBox from '@workbench/approvals/ApprovalBox.vue';
import ApprovalCode from '@workbench/approvals/ApprovalCode.vue';
import QueryState from '@workbench/components/QueryState.vue';
import { computed } from 'vue';
import { indentJson } from '../beautify';
import ApiRequestView from './ApiRequestView.vue';
import ExecFields from './ExecFields.vue';
import ExecRawCommand from './ExecRawCommand.vue';
import FilterBox from './FilterBox.vue';
import FlushEditor from './FlushEditor.vue';
import { usePendingResponse } from './pendingResponse';
import ResultReview from './ResultReview.vue';
import StagedKeepList from './StagedKeepList.vue';

// The held exec output: exactly what the agent gets on Send. curl shows its request as the card did,
// the other binaries their command as fields. Every byte shown comes from the pending-response query, never from the payload.
const props = defineProps<{ item: ApprovalItem }>();

const payload = computed(() => execResponsePayloadSchema.parse(props.item.payload));
// The item id is "exec.response:<requestId>"; the held output is fetched by request id.
const requestId = computed(() => props.item.id.slice(props.item.kind.length + 1));
const response = usePendingResponse(() => requestId.value);

const text = computed(() => response.data.value?.text ?? '');
const keep = computed(() => response.data.value?.keep ?? []);
const failed = computed(() => payload.value.isError);
const json = computed(() => (failed.value ? null : indentJson(text.value)));
const views = [
  { value: 'result', label: t('studio.http.diff.after.label'), testid: 'exec-review-view-result' },
];
</script>

<template>
  <div class="flex flex-col gap-2" data-testid="exec-review-body">
    <ApprovalBox v-if="!response.isSuccess.value" testid="exec-review-box-state">
      <QueryState :query="response" variant="inline" :is-empty="() => false" />
    </ApprovalBox>
    <QueryState v-else :query="response" variant="inline" :is-empty="() => false">
      <ResultReview
        testid-prefix="exec-review"
        :views="views"
        :label="t('studio.dbMcp.approval.query.responseViews.aria')"
      >
        <template #request>
          <ApiRequestView
            v-if="payload.response"
            :method="payload.response.method"
            :url="payload.response.url"
            :headers="payload.response.request.headers"
            :body="payload.response.request.body"
            :variables="payload.response.request.variables"
            :kept="payload.response.request.kept"
          />
          <template v-else-if="payload.view">
            <ExecFields :fields="payload.view.fields" prefix="exec-review" :effect="payload.effect">
              <ExecRawCommand :view="payload.view" prefix="exec-review" />
            </ExecFields>
          </template>
        </template>
        <template #view-result>
          <FieldError v-if="failed" class="whitespace-pre-wrap" data-testid="exec-review-result">{{
            text
          }}</FieldError>
          <FlushEditor
            v-else-if="json !== null"
            :doc="json"
            language="json"
            data-testid="exec-review-result"
          />
          <ApprovalCode v-else data-testid="exec-review-result">{{ text }}</ApprovalCode>
        </template>
        <template #mask>
          <span
            v-if="payload.response?.masked.length"
            class="text-kira-sm text-subtle"
            data-testid="exec-review-mask"
            >{{
              t('studio.dbMcp.approval.api.masked.status', {
                names: payload.response.masked.join(', '),
              })
            }}</span
          >
        </template>
        <template #script>
          <FilterBox :select="payload.select" :keeps="payload.keeps" testid-prefix="exec-review" />
        </template>
        <template #after>
          <ApprovalBox v-if="keep.length" testid="exec-review-box-keep">
            <StagedKeepList :keep="keep" :request-id="requestId" testid="exec-review-keep" />
          </ApprovalBox>
        </template>
      </ResultReview>
    </QueryState>
  </div>
</template>
