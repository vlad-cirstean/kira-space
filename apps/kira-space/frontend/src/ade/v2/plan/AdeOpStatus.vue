<script setup lang="ts">
import Spinner from '@theme/components/Spinner.vue';
import { Badge } from '@theme/components/ui/badge';
import { computed } from 'vue';
import { opLoadingText, useAdeOpsStore } from '../state/adeOps';

const props = defineProps<{ taskId?: string; sessionId?: string }>();
const store = useAdeOpsStore();
const op = computed(() => {
  if (props.sessionId) return store.forSession(props.sessionId)[0];
  if (!props.taskId) return undefined;
  return store.forTask(props.taskId)[0];
});
</script>

<template>
  <Badge v-if="op" variant="info" data-testid="ade-op-status" :data-op="op.kind">
    <Spinner :size="12" label="" />
    {{ opLoadingText(op.kind) }}
  </Badge>
</template>
