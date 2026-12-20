<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { type NeedsItem, needsKindLabel, statusChips } from './board/needsYou';
import type { StatusLabel } from './board/status';
import { actorLabel } from './details/timelineLine';

// A task's status chips: up to three distinct waits, most urgent first, then `+N`; with no wait
// it is parked, else the status text. The tooltip lists every wait. `waits` arrive most urgent
// first.
const props = defineProps<{ status: StatusLabel; waits: readonly NeedsItem[]; parked?: boolean }>();

const top = computed(() => props.waits[0]);
const noTracking = computed(() => (props.parked ? t('space.ade.board.noTracking.label') : ''));
const text = computed(() => noTracking.value || props.status.text);
const shown = computed(() => statusChips(props.waits));
const first = computed(() => shown.value.chips[0]);
const kind = computed(() => first.value?.kind ?? (props.parked ? 'parked' : 'status'));
const tone = computed(() => first.value?.tone);
const label = computed(() => first.value?.label ?? text.value);
const extra = computed(() => shown.value.chips.slice(1));
const waitingOn = computed(() => (top.value || props.parked ? '' : props.status.waitingOn));
const rows = computed(() => {
  const waits = props.waits.map((w) => ({
    label: needsKindLabel(w.kind),
    key: w.id,
    value: w.subject || w.what,
    class: w.subject ? 'font-data' : undefined,
  }));
  const by = props.status.by;
  return by
    ? [...waits, { label: t('space.ade.status.setBy.label'), value: actorLabel(by) }]
    : waits;
});
</script>

<template>
  <span class="inline-flex min-w-0 items-center gap-1.5">
    <Tooltip :disabled="!rows.length">
      <TooltipTrigger as-child>
        <span class="flex min-w-0 items-center gap-1">
          <Badge
            :variant="tone ?? 'default'"
            class="min-w-0 truncate"
            data-testid="ade-task-status"
            :data-kind="kind"
            :data-tone="tone ?? ''"
            >{{
              label
            }}</Badge
          >
          <Badge
            v-for="c in extra"
            :key="c.kind"
            :variant="c.tone"
            class="min-w-0 truncate"
            data-testid="ade-task-status-extra"
            :data-kind="c.kind"
            :data-tone="c.tone"
            >{{
              c.label
            }}</Badge
          >
          <Badge v-if="shown.more" class="shrink-0" data-testid="ade-task-status-more"
            >+{{ shown.more }}</Badge
          >
        </span>
      </TooltipTrigger>
      <TooltipContent>
        <TooltipDetails :title="text" :hint="status.waitingOn" :rows="rows" />
      </TooltipContent>
    </Tooltip>
    <span
      v-if="waitingOn"
      class="truncate text-kira-sm text-muted-foreground"
      data-testid="ade-task-waiting-on"
      >{{
        waitingOn
      }}</span
    >
  </span>
</template>
