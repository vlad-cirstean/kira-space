<script setup lang="ts">
import type { RoutedPrompt } from '@shared/domain/prompts';
import { useTimeout } from '@vueuse/core';
import { computed, defineAsyncComponent, onBeforeUnmount, ref, watch } from 'vue';
import { useHandovers, useTaskArtifacts } from '../queries';
import { useAdeStageDialogStore } from '../state/adeStageDialog';

const AdeStageDialog = defineAsyncComponent(() => import('./AdeStageDialog.vue'));

// Routed `handover` popup (`entry.ref` is the task id): Not now keeps the draft and withdraws the
// popup; the X only hides it here.
const props = defineProps<{ entry: RoutedPrompt; more: number }>();
const emit = defineEmits<{ hide: [] }>();
const store = useAdeStageDialogStore();

// Opens once with text and links in the first frame: the draft comes from the DB-only handovers
// read (the board can trail); slow artifacts get a brief wait. A later board push must not reseed
// the dialog under typed notes.
const handovers = useHandovers(() => props.entry.ref);
const artifacts = useTaskArtifacts(() => props.entry.ref);
const ARTIFACTS_GRACE_MS = 400;
const { ready: graceOver } = useTimeout(ARTIFACTS_GRACE_MS, { controls: true });
const ready = computed(
  () =>
    handovers.isSuccess.value &&
    !handovers.isFetching.value &&
    (artifacts.isFetched.value || graceOver.value),
);

const opened = ref(false);
watch(
  ready,
  (r) => {
    if (!r || opened.value) return;
    opened.value = true;
    const seed = handovers.data.value?.handovers.filter((h) => h.state === 'draft' && !h.dismissed);
    store.open({ taskId: props.entry.ref, routed: true, seed });
  },
  { immediate: true },
);
onBeforeUnmount(() => {
  if (store.routed && store.taskId === props.entry.ref) store.close();
});

async function notNow(): Promise<void> {
  await store.dismiss();
  emit('hide');
}
</script>

<template>
  <AdeStageDialog v-if="opened" routed @close="emit('hide')" @not-now="notNow" />
</template>
