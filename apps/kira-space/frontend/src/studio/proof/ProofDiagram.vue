<script setup lang="ts">
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import { computedAsync } from '@vueuse/core';
import { errorText } from '@workbench/bridge/codedError';
import { computed, ref, watch } from 'vue';
import MonacoHost from '../editor/MonacoHost.vue';
import { DiagramTooLargeError, renderDiagram } from './diagramRender';
import { useDiagramTheme } from './diagramTheme';

// One mermaid block: sanitized SVG, or the parser message above the source. The parent scrolls.
const props = defineProps<{
  source: string;
  description: string;
  /** `pane` fills its parent; `content` takes the height of the drawing (the Details tab). */
  fit?: 'pane' | 'content';
}>();
const emit = defineEmits<{ ready: [] }>();

const theme = useDiagramTheme();
const failure = ref<unknown>(null);
const svg = computedAsync(
  async () => {
    failure.value = null;
    return renderDiagram(props.source, theme.value);
  },
  null,
  { onError: (err) => (failure.value = err) },
);

// The header keyword (first line that is not blank or a %% comment).
const diagramType = computed(() => {
  const head = props.source.split('\n').find((l) => l.trim() !== '' && !l.trim().startsWith('%%'));
  return head?.trim().split(/[\s;]/)[0] ?? '';
});

// Ready once drawn or failed, so a capture never shows a half-drawn block.
let announced = false;
function announce(): void {
  if (announced) return;
  announced = true;
  emit('ready');
}
watch(svg, (value) => {
  if (value) announce();
});
watch(failure, (err) => {
  if (err) announce();
});
</script>

<template>
  <div
    v-if="failure"
    :class="cn('flex min-h-0 flex-col', fit !== 'content' && 'size-full')"
    data-testid="proof-diagram-error"
  >
    <EmptyState
      icon="warning"
      :title="t('studio.proof.diagram.invalid.title')"
      :description="
        failure instanceof DiagramTooLargeError
          ? t('studio.proof.diagram.tooLarge.body')
          : errorText(failure)
      "
    />
    <div
      :class="fit === 'content' ? 'h-48' : 'min-h-0 flex-1'"
      :aria-label="t('studio.proof.diagram.source.label')"
      data-testid="proof-diagram-source"
    >
      <MonacoHost :doc="source" language="plain" readonly force-wrap />
    </div>
  </div>
  <figure
    v-else
    class="m-0 min-h-0"
    :class="fit !== 'content' && 'size-full'"
    :aria-label="t('studio.proof.diagram.region.aria', { description })"
    data-testid="proof-diagram"
    :data-diagram-type="diagramType"
  >
    <!-- svg is sanitized twice: mermaid strict mode, then a private DOMPurify pass (diagramRender.ts). -->
    <div class="select-text overflow-x-auto py-2" v-html="svg"></div>
  </figure>
</template>
