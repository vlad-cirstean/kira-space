<script setup lang="ts">
import { needsKindLabel } from '@ade/board/needsYou';
import { THEME_TONE } from '@ade/tones';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { FieldDescription } from '@theme/components/ui/field';
import { t } from '@theme/i18n';
import { TONE_BADGE } from '@theme/lib/statusTone';
import { useApprovals } from '@workbench/approvals/approvalsQueries';
import { formatRelative } from '@workbench/behaviour/format';
import ColourChip from '@workbench/components/ColourChip.vue';
import QueryState from '@workbench/components/QueryState.vue';
import { computed } from 'vue';
import PermissionHint from '../components/PermissionHint.vue';
import PhoneApprovals from '../components/PhoneApprovals.vue';
import PhoneNeedsButtons from '../components/PhoneNeedsButtons.vue';
import PhoneNeedsDialogs from '../components/PhoneNeedsDialogs.vue';
import { useNeedsActions } from '../state/useNeedsActions';
import { usePhoneBoard } from '../state/usePhoneBoard';

// An agent waiting in its Claude Code session can be answered here, or taken over when a run is
// stuck.
const { model, boardQuery } = usePhoneBoard();
const { data: approvals } = useApprovals();
const actions = useNeedsActions();
const needsAgentInput = computed(
  () =>
    !actions.canReply.value &&
    !!model.value?.needs.items.some(
      (n) => n.sessionId && (n.kind === 'question' || n.kind === 'stuck run'),
    ),
);
</script>

<template>
  <section class="flex flex-col" data-testid="needs-screen">
    <PhoneApprovals />
    <QueryState :query="boardQuery" :is-empty="() => false">
      <template #error>
        <Alert variant="error" strip data-testid="needs-error">{{
          t('mobile.needs.loadError.error')
        }}</Alert>
      </template>
      <template v-if="model">
        <EmptyState
          v-if="model.needs.empty && !approvals?.length"
          fill
          icon="check"
          data-testid="needs-empty"
          :title="t('mobile.needs.list.empty')"
          :description="model.needs.footer"
        />
        <template v-else-if="!model.needs.empty">
          <PermissionHint v-if="needsAgentInput" :what="t('mobile.needs.replyOff.hint')" />
          <ul class="m-0 flex list-none flex-col p-0">
            <li
              v-for="item in model.needs.items"
              :key="item.id"
              class="flex flex-col gap-1 border-b border-border px-3 py-3"
              data-testid="needs-item"
              :data-kind="item.kind"
            >
              <span class="flex items-center gap-2">
                <Badge :variant="TONE_BADGE[THEME_TONE[item.tone]]">{{
                  needsKindLabel(item.kind)
                }}</Badge>
                <span class="text-kira-sm text-subtle">{{
                  item.ageMs === null ? '' : formatRelative(0, item.ageMs)
                }}</span>
                <RouterLink
                  :to="{ name: 'task', params: { taskId: item.taskId } }"
                  class="ml-auto min-w-0 no-underline"
                  data-testid="needs-task"
                  ><ColourChip :hue="model.cards.get(item.taskId)?.hue ?? null"
                    ><span class="truncate">{{
                      model.cards.get(item.taskId)?.title
                    }}</span></ColourChip
                  ></RouterLink
                >
              </span>
              <span class="text-kira-md">{{ item.what }}</span>
              <span v-if="item.detail" class="text-kira-sm text-muted-foreground">{{
                item.detail
              }}</span>
              <span v-if="item.scope" class="text-kira-sm text-subtle">{{ item.scope }}</span>
              <PhoneNeedsButtons
                v-if="actions.canReply.value && item.sessionId"
                :kind="item.kind"
                :session-id="item.sessionId"
                @reply="actions.replying.value = { sessionId: item.sessionId, context: item.what }"
                @take-over="actions.askTakeOver(item.sessionId, item.what)"
              />
            </li>
          </ul>
          <FieldDescription class="px-3 py-2" data-testid="needs-footer">{{
            model.needs.footer
          }}</FieldDescription>
        </template>
      </template>
    </QueryState>
    <PhoneNeedsDialogs :actions="actions" />
  </section>
</template>
