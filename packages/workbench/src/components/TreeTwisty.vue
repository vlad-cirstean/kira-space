<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import type { HTMLAttributes } from 'vue';

// Shared disclosure triangle: `hasChildren` hides it (`invisible` keeps layout) and gates the emit;
// click stops propagation. `ariaExpanded`/`testid` serve GitPanel's expand button.
const props = withDefaults(
  defineProps<{
    expanded: boolean;
    hasChildren: boolean;
    ariaExpanded?: boolean;
    testid?: string;
    class?: HTMLAttributes['class'];
  }>(),
  { testid: 'tree-twisty' },
);
const emit = defineEmits<{ toggle: [] }>();

function onClick(e: MouseEvent): void {
  e.stopPropagation();
  if (props.hasChildren) emit('toggle');
}
</script>

<template>
  <button
    type="button"
    tabindex="-1"
    :class="
      cn(
        'flex size-3.5 shrink-0 items-center justify-center border-0 bg-transparent p-0 text-muted-foreground',
        !hasChildren && 'invisible',
        props.class,
      )
    "
    :aria-label="expanded ? t('common.action.collapse.label') : t('common.action.expand.label')"
    :aria-expanded="ariaExpanded"
    :data-testid="testid"
    @click="onClick"
  >
    <slot>
      <CodiconIcon :name="expanded ? 'chevron-down' : 'chevron-right'" :size="13" />
    </slot>
  </button>
</template>
