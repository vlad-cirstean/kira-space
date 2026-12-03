<script setup lang="ts">
// TimestampPane.vue's `.ts-reading` shared by its four readings (local, UTC, relative, unparseable).
defineProps<{ subtle?: boolean }>();
</script>

<template>
  <span class="whitespace-nowrap" :class="{ 'text-subtle': subtle }"><slot /></span>
</template>
