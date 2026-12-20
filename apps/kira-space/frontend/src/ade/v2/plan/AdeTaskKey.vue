<script setup lang="ts">
import { computed } from 'vue';
import { useAdeBoardUiStore } from '../state/adeBoardUi';
import { TASK_KEY } from './taskGrid';
import type { CardModel } from './usePlanModel';

// Hidden while the title is renamed so the input gets the room.
const props = defineProps<{ card: CardModel }>();

const ui = useAdeBoardUiStore();
const editing = computed(
  () => ui.rowEdit?.taskId === props.card.task.id && ui.rowEdit.field === 'title',
);
</script>

<template>
  <span v-if="card.issueKey && !editing" :class="TASK_KEY" data-testid="ade-task-key">{{
    card.issueKey
  }}</span>
</template>
