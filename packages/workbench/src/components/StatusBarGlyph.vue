<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';

// Glyph of a status bar item.
defineProps<{ icon: string }>();
</script>

<template>
  <CodiconIcon :name="icon" :size="12" />
</template>
