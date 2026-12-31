<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import InlineState from '@theme/components/InlineState.vue';
import { Alert } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import QueryState from '@workbench/components/QueryState.vue';
import PhoneApprovals from '../components/PhoneApprovals.vue';
import PhonePlanBand from '../components/PhonePlanBand.vue';
import PhoneTaskRow from '../components/PhoneTaskRow.vue';
import { usePhoneBoard } from '../state/usePhoneBoard';

// The desktop Plan's own timeline: same order, bands and labels. A day with no task is hidden,
// except Today.
const { model, boardQuery, settingsQuery, nowMs } = usePhoneBoard();
</script>

<template>
  <section class="flex flex-col" data-testid="plan-screen">
    <PhoneApprovals />
    <QueryState :query="settingsQuery" variant="inline" :is-empty="() => false">
      <template #loading><span /></template>
      <template #error>
        <Alert variant="warn" strip data-testid="plan-settings-error">{{
          t('mobile.plan.settingsError.error')
        }}</Alert>
      </template>
      <span />
    </QueryState>
    <QueryState :query="boardQuery" :is-empty="() => false">
      <template #error>
        <Alert variant="error" strip data-testid="plan-error">{{
          t('mobile.plan.loadError.error')
        }}</Alert>
      </template>
      <EmptyState
        v-if="model && !model.groups.some((g) => g.tasks.length)"
        fill
        icon="tasklist"
        data-testid="plan-empty"
        :title="t('mobile.plan.list.empty')"
        :description="t('mobile.plan.list.emptyHint')"
      />
      <template v-else-if="model">
        <div
          v-for="{ band, tasks } in model.groups"
          :key="band.source.key"
          data-testid="plan-group"
          :data-band="band.source.label"
        >
          <PhonePlanBand :band="band" />
          <ul class="m-0 flex list-none flex-col gap-2 px-3 pb-1.5 pt-1">
            <PhoneTaskRow v-for="task in tasks" :key="task.task.id" :task="task" :now-ms="nowMs" />
            <li v-if="!tasks.length" class="-mx-1.5" data-testid="plan-band-empty">
              <InlineState kind="empty">{{ t('mobile.plan.band.today.empty') }}</InlineState>
            </li>
          </ul>
        </div>
      </template>
    </QueryState>
  </section>
</template>
