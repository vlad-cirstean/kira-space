<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { formatAgeCompact, formatRelative } from '@theme/format';
import { t } from '@theme/i18n';
import StatusBarItem from '@workbench/components/StatusBarItem.vue';
import { computed } from 'vue';
import { useBlameStatusStore } from '../state/blameStatus';
import { blameLineTooltip } from '../views/repo/blameLine';

// Blame of the cursor line: author and age, the subject in the tooltip. Files windows only; 'none'
// and 'uncommitted' render nothing.
const store = useBlameStatusStore();
const blame = computed(() => (store.status.kind === 'resolved' ? store.status : null));
const tooltip = computed(() => (blame.value ? blameLineTooltip(blame.value) : null));
const text = computed(() =>
  blame.value
    ? t('common.commaPair.label', {
        first: blame.value.author,
        second: formatAgeCompact(blame.value.authorTimeSeconds),
      })
    : '',
);
const label = computed(() =>
  blame.value && tooltip.value
    ? t('space.repo.blame.status.aria', {
        author: blame.value.author,
        when: formatRelative(blame.value.authorTimeSeconds * 1000),
        subject: tooltip.value.subject,
      })
    : undefined,
);

function reveal(): void {
  if (blame.value) store.reveal?.(blame.value.sha);
}
</script>

<template>
  <StatusBarItem
    v-if="blame"
    icon="git-commit"
    :label="label"
    :disabled="!store.reveal"
    data-testid="blame-status"
    @click="reveal"
  >
    <span class="max-w-60 truncate">{{ text }}</span>
    <template #tip>
      <TooltipDetails
        v-if="tooltip"
        :title="tooltip.subject"
        :rows="[
          { label: t('common.field.author.label'), value: tooltip.author },
          { label: t('common.field.date.label'), value: tooltip.date },
        ]"
        :hint="store.reveal ? t('space.repo.blame.reveal.hint') : undefined"
      />
    </template>
  </StatusBarItem>
</template>
