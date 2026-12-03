<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import type { HTMLAttributes } from 'vue';

// The disclosure-triangle button shared by TreeRow.vue, CollectionRow.vue, AdeFileTreeRow.vue and
// GitPanel.vue's repo-row expand. `hasChildren` both hides the button (`invisible` keeps its layout
// slot, so sibling content never reflows) and gates the emit (only emit while there is something to
// expand). Click always stops propagation: a twisty click must not leak to the row underneath.
//
// `ariaExpanded`/`testid` are optional escape hatches for GitPanel.vue's worktree-expand button,
// whose markup carries a real `aria-expanded` and `data-testid="repo-row-expand"`
// (`repo-workspace.spec.ts` depends on it) rather than the default `tree-twisty`.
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
