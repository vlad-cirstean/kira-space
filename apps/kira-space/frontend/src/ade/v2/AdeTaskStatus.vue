<script setup lang="ts">
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { type NeedsItem, needsKindLabel, statusChipLabel, WAIT_TONE } from './board/needsYou';
import type { StatusLabel } from './board/status';

// A task's one status chip: its most urgent wait, else it is parked, else the status text. The
// tooltip lists every wait. `waits` arrive most urgent first.
const props = defineProps<{ status: StatusLabel; waits: readonly NeedsItem[]; parked?: boolean }>();

const top = computed(() => props.waits[0]);
const notMerging = computed(() => (props.parked ? t('space.ade.board.notMerging.label') : ''));
const text = computed(() => notMerging.value || props.status.text);
const label = computed(() => statusChipLabel(text.value, props.waits));
const kind = computed(() => top.value?.kind ?? (props.parked ? 'parked' : 'status'));
const tone = computed(() => (top.value ? WAIT_TONE[top.value.kind] : undefined));
const waitingOn = computed(() => (top.value || props.parked ? '' : props.status.waitingOn));
const rows = computed(() =>
  props.waits.map((w) => ({ label: needsKindLabel(w.kind), value: w.what })),
);
</script>

<template>
  <span class="inline-flex min-w-0 items-center gap-1.5">
    <Tooltip :disabled="!waits.length">
      <TooltipTrigger as-child>
        <Badge
          :variant="tone ?? 'default'"
          class="max-w-full truncate"
          data-testid="ade-task-status"
          :data-kind="kind"
          :data-tone="tone ?? ''"
          >{{
            label
          }}</Badge
        >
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
