<script setup lang="ts">
import type { useNeedsActions } from '../state/useNeedsActions';
import ReplySheet from './ReplySheet.vue';

defineProps<{ actions: ReturnType<typeof useNeedsActions> }>();
</script>

<template>
  <ReplySheet
    :open="actions.replying.value !== null"
    :session-id="actions.replying.value?.sessionId ?? ''"
    :context="actions.replying.value?.context ?? ''"
    @close="actions.replying.value = null"
  />
</template>
