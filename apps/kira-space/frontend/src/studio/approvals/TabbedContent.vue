<script setup lang="ts">
import SecondaryTabs, { type SecondaryTabItem } from '@theme/components/SecondaryTabs.vue';
import { computed } from 'vue';
import { useCodeLineHeight } from './codeLine';

// Content with text tabs in their own right column, so code never runs under them. Tab words centre
// on the first code line.
const props = defineProps<{
  items: readonly SecondaryTabItem[];
  label: string;
  tabs: boolean;
  /** Height of the first content line; the code line height when absent. */
  firstLine?: number;
}>();
const view = defineModel<string>({ required: true });
const codeLine = useCodeLineHeight();
const lineHeight = computed(() => props.firstLine ?? codeLine.value);
</script>

<template>
  <div class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-3">
    <div class="min-w-0"><slot /></div>
    <div v-if="tabs" class="flex items-center" :style="{ height: `${lineHeight}px` }">
      <SecondaryTabs v-model="view" variant="text" :items="items" :aria-label="label" />
    </div>
  </div>
</template>
