<script setup lang="ts">
// TimestampPane.vue `.ts-reading`, shared by its four readings.
defineProps<{ subtle?: boolean }>();
</script>

<template>
  <span class="whitespace-nowrap" :class="{ 'text-subtle': subtle }"><slot /></span>
</template>
