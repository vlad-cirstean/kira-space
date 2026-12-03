<script setup lang="ts">
/** Refresh (`F5`): calls `GraphViewState.refresh()` (already no-ops while running); spins only while `loading ===
 *  "refreshing"`. A `refsChanged` event shows a dot (backup for a missed auto-refresh), cleared when refreshing ends.
 *  `F5` is handled by `CommitGrid.vue`, which emits `refresh` to the exposed `refresh()`: one implementation, shared
 *  `hasPendingChange`. */
import StatusDot from '@theme/components/StatusDot.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { computed, ref, watch } from 'vue';
import { ASYNC_FAILURES, type AsyncFailure } from '../state/asyncFailures.ts';
import type { GraphViewState } from '../state/graphView.ts';
import type { RepoState } from '../state/repo.ts';

const props = defineProps<{
  graphView: GraphViewState;
  repoState: RepoState;
  reportError: (err: unknown, failure: AsyncFailure) => void;
}>();

const hasPendingChange = ref(false);

watch(
  () => props.repoState.lastChange.value,
  (change) => {
    if (change?.kind === 'refsChanged') hasPendingChange.value = true;
  },
);

// Clear on ANY completed refresh (auto-refresh shares the `'refreshing'` state), or the dot becomes permanent noise.
watch(
  () => props.graphView.loading.value,
  (state, previous) => {
    if (previous === 'refreshing' && state !== 'refreshing') hasPendingChange.value = false;
  },
);

const isBusy = computed(() => props.graphView.loading.value !== 'idle');
const isRefreshing = computed(() => props.graphView.loading.value === 'refreshing');
const blockedByLoad = computed(() => isBusy.value && !isRefreshing.value);

async function doRefresh(): Promise<void> {
  if (isBusy.value) return;
  try {
    await props.graphView.refresh();
  } catch (err) {
    props.reportError(err, ASYNC_FAILURES.refresh);
  }
}

defineExpose({ refresh: doRefresh });
</script>

<template>
  <TooltipIconButton
    icon="refresh"
    :label="
      hasPendingChange ? t('git.toolbar.refreshPending.hint') : t('common.action.refresh.label')
    "
    :aria-label="t('common.action.refresh.label')"
    :shortcut="hasPendingChange ? undefined : 'view.refresh'"
    class="relative"
    :pending="isRefreshing"
    :disabled="blockedByLoad"
    @click="doRefresh"
  >
    <template #badge>
      <StatusDot
        v-if="hasPendingChange"
        class="absolute top-0.5 right-0.5"
        tone="info"
        aria-hidden="true"
      />
    </template>
  </TooltipIconButton>
</template>
