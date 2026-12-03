<script setup lang="ts">
import { Tooltip, TooltipContent, TooltipTrigger } from '@theme/components/ui/tooltip';
import { useResizeObserver } from '@vueuse/core';
import { computed, ref, useTemplateRef } from 'vue';

// Single-line truncating span; the tooltip shows the full text only while cut off. `split="path"`
// keeps the file name and truncates the directory. Virtual rows use `AttributeTooltip` (DOM-cheap).
const props = defineProps<{ text: string; split?: 'path' }>();

const el = useTemplateRef<HTMLElement>('el');
const overflowing = ref(false);
useResizeObserver(el, () => {
  const node = el.value;
  overflowing.value = node !== null && node.scrollWidth > node.clientWidth;
});

const parts = computed(() => {
  const at = props.text.lastIndexOf('/');
  return at < 0
    ? { dir: '', name: props.text }
    : { dir: props.text.slice(0, at + 1), name: props.text.slice(at + 1) };
});
</script>

<template>
  <Tooltip :disabled="!overflowing">
    <TooltipTrigger as-child>
      <span v-if="split === 'path'" class="flex min-w-0">
        <span ref="el" class="min-w-0 truncate">{{ parts.dir }}</span>
        <span class="shrink-0">{{ parts.name }}</span>
      </span>
      <span v-else ref="el" class="block min-w-0 truncate"><slot>{{ text }}</slot></span>
    </TooltipTrigger>
    <TooltipContent>{{ text }}</TooltipContent>
  </Tooltip>
</template>
