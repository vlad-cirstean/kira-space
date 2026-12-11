<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';

// Glyph of a status bar item; absent when the item's slot brings its own (a Spinner).
defineProps<{ icon?: string }>();
</script>

<template>
  <CodiconIcon v-if="icon" :name="icon" :size="12" />
</template>
