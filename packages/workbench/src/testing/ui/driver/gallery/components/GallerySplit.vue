<script setup lang="ts">
import { ResizeHandle } from '@theme/components/ui/resizable';
import { ref } from 'vue';

// Two panes and the real resize handle between them, as `kira_ui`'s split panes draw them.
const props = defineProps<{
  testid: string;
  axis: 'x' | 'y';
  size: number;
  min: number;
  max?: number;
  first: string;
  second: string;
}>();

const size = ref(props.size);
</script>

<template>
  <div class="flex h-full" :class="axis === 'x' ? 'flex-row' : 'flex-col'" :data-testid="testid">
    <div class="overflow-hidden p-2" :style="{ flex: `0 0 ${size}px` }">{{ first }}</div>
    <ResizeHandle
      :axis="axis"
      :size="size"
      :min="min"
      :max="max"
      :label="first"
      @live="size = $event"
      @commit="size = $event"
    />
    <div class="min-h-0 min-w-0 flex-1 overflow-hidden p-2">{{ second }}</div>
  </div>
</template>
