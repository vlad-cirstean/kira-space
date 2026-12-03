<script setup lang="ts">
// Screen-reader copy of a menu row's hint (`aria-describedby` points at `id`); the visible tooltip
// never reaches keyboard users.
import { plainText, type TextPart } from '@theme/varText';

defineProps<{ id: string; testId: string; hint: string | readonly TextPart[] }>();
</script>

<template>
  <span :id="id" :data-testid="testId" class="sr-only">{{
    plainText(typeof hint === 'string' ? [hint] : hint)
  }}</span>
</template>
