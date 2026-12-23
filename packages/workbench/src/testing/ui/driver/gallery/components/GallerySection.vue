<script setup lang="ts">
import SectionHeading from '@theme/components/SectionHeading.vue';

// One labelled box of a gallery page, as `kira_ui::gallery` draws it: the heading carries
// `gallery-<title>`.
defineProps<{ title: string; width?: number; height?: number }>();
</script>

<template>
  <section class="flex flex-col gap-1">
    <SectionHeading :label="title" :data-testid="`gallery-${title}`" />
    <div
      class="overflow-hidden border border-border"
      :style="{ width: `${width ?? 300}px`, height: `${height ?? 220}px` }"
    >
      <slot />
    </div>
  </section>
</template>
