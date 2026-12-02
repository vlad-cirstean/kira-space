<script setup lang="ts">
import type { ProofMarkdownPayload } from '@shared/domain/proof';
import { t } from '@theme/i18n';
import { cn } from '@theme/lib/utils';
import { computedAsync, useScroll } from '@vueuse/core';
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue';
import { type MarkdownSegment, markdownSegments } from './markdownRender';
import ProofDiagram from './ProofDiagram.vue';

// One markdown step: prose and tables as HTML, each mermaid fence drawn by ProofDiagram. Scrolls as
// one pane; its saved scroll comes back once every block has drawn.
const props = defineProps<{
  payload: ProofMarkdownPayload;
  description: string;
  seed: { top: number; left: number };
  /** `pane` scrolls inside its parent; `content` takes the height of the text (the Details tab). */
  fit?: 'pane' | 'content';
}>();
const emit = defineEmits<{ 'update:scroll': [top: number, left: number]; ready: [] }>();

const segments = computedAsync<MarkdownSegment[] | null>(
  () => markdownSegments(props.payload.text),
  null,
);
const diagramCount = computed(
  () => segments.value?.filter((s) => s.kind === 'mermaid').length ?? 0,
);
const drawn = ref(0);
watch(segments, () => (drawn.value = 0));

const root = useTemplateRef<HTMLElement>('root');
const { x, y } = useScroll(root);
watch([x, y], ([left, top]) => emit('update:scroll', top, left));

let announced = false;
watch(
  () => segments.value !== null && drawn.value >= diagramCount.value,
  async (done) => {
    if (!done || announced) return;
    announced = true;
    await nextTick();
    x.value = props.seed.left;
    y.value = props.seed.top;
    emit('ready');
  },
  { immediate: true },
);
</script>

<template>
  <section
    ref="root"
    :class="
      cn(
        'kira-prose select-text bg-bg p-3 font-ui text-fg text-kira-md leading-normal',
        fit === 'content' ? 'overflow-x-auto' : 'h-full min-h-0 overflow-auto',
      )
    "
    :aria-label="t('studio.proof.markdown.region.aria', { description })"
    data-testid="proof-markdown"
  >
    <template v-for="(seg, i) in segments ?? []" :key="i">
      <!-- markdown-it escapes all text (html:false), so the HTML holds only its own tags. -->
      <div
        v-if="seg.kind === 'html'"
        class="[&>*]:max-w-prose [&>pre]:max-w-none [&>table]:max-w-none"
        v-html="seg.html"
      ></div>
      <ProofDiagram
        v-else
        :source="seg.source"
        :description="description"
        fit="content"
        @ready="drawn += 1"
      />
    </template>
  </section>
</template>
