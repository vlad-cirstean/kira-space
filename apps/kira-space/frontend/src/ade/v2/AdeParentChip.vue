<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TooltipDetails from '@theme/components/TooltipDetails.vue';
import { Badge } from '@theme/components/ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import type { ParentModel } from './plan/usePlanModel';

// An archived parent shows muted and does not select: it is off the board.
const props = defineProps<{ parent: ParentModel; iconOnly?: boolean }>();
const emit = defineEmits<{ select: [] }>();

const hint = computed(() =>
  props.parent.archived
    ? [t('space.ade.orchestrator.parent.archived.tooltip')]
    : [
        t('space.ade.orchestrator.parent.tooltip'),
        '\n',
        t('space.ade.orchestrator.parent.click.tooltip'),
      ],
);
</script>

<template>
  <Tooltip>
    <TooltipTrigger as-child>
      <Badge
        v-if="parent.archived"
        variant="default"
        class="min-w-0 shrink"
        :class="iconOnly ? '' : 'max-w-40'"
        data-testid="ade-parent-chip"
        data-archived="true"
      >
        <CodiconIcon name="organization" :size="12" />
        <span v-if="!iconOnly" class="truncate">{{ parent.title }}</span>
      </Badge>
      <Badge
        v-else
        as-child
        variant="info"
        class="min-w-0 shrink"
        :class="iconOnly ? '' : 'max-w-40'"
      >
        <button
          type="button"
          :aria-label="t('space.ade.orchestrator.parent.open.aria', { title: parent.title })"
          data-testid="ade-parent-chip"
          @click.stop="emit('select')"
        >
          <CodiconIcon name="organization" :size="12" />
          <span v-if="!iconOnly" class="truncate">{{ parent.title }}</span>
        </button>
      </Badge>
    </TooltipTrigger>
    <TooltipContent>
      <TooltipDetails :title="parent.title" :hint-parts="hint" />
    </TooltipContent>
  </Tooltip>
</template>
