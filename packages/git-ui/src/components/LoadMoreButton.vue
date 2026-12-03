<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
/** Explicit "load more" (`pageSize` rows, no infinite scroll): click calls `loadMore()`, Alt/Option-click
 *  `loadAll()`. One shared `loading` state makes a second press a no-op. No live region of its own: the single polite
 *  one announces load outcomes. */
import { Button } from '@theme/components/ui/button';
import { t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { formatCount } from '@workbench/behaviour/format';
import { computed } from 'vue';
import { ASYNC_FAILURES, type AsyncFailure } from '../state/asyncFailures.ts';
import type { GraphViewState } from '../state/graphView.ts';

const props = defineProps<{
  graphView: GraphViewState;
  pageSize: number;
  reportError: (err: unknown, failure: AsyncFailure) => void;
}>();

const isLoading = computed(() => props.graphView.loading.value !== 'idle');

const buttonLabel = computed(() => {
  const remaining = props.graphView.remaining.value;
  if (isLoading.value) {
    return t('git.loadMore.busy.label', { remaining: formatCount(remaining) });
  }
  if (remaining < props.pageSize) {
    return t('git.loadMore.last.label', { count: remaining });
  }
  return t('git.loadMore.page.label', {
    pageSize: formatCount(props.pageSize),
    remaining: formatCount(remaining),
  });
});

function handlePress(event: MouseEvent): void {
  if (isLoading.value) return;
  const load = event.altKey ? props.graphView.loadAll() : props.graphView.loadMore();
  load.catch((err: unknown) => props.reportError(err, ASYNC_FAILURES.loadMoreHistory));
}

function handleCancel(): void {
  props.graphView.cancelLoad();
}
</script>

<template>
  <!-- `remaining > 0` closes the zero-chunk hole (a re-stream emitting no chunk leaves no signal). Visible while
       `isLoading` so Cancel stays. -->
  <div
    v-if="!graphView.exhausted.value && (isLoading || graphView.remaining.value > 0)"
    class="flex items-center justify-center gap-1 py-1 px-2 shrink-0"
  >
    <TextTooltip :text="t('git.loadMore.loadAll.hint')">
      <Button variant="toolbar" size="kira" :pending="isLoading" @click="handlePress"
        ><CodiconIcon name="fold-down" :size="13" />
        {{ buttonLabel }}
      </Button>
    </TextTooltip>
    <Button
      v-if="isLoading"
      variant="toolbar"
      size="kira"
      :aria-label="t('git.loadMore.cancel.aria')"
      @click="handleCancel"
      ><CodiconIcon :name="ICON.stop" :size="13" />
      {{ t('common.action.cancel.label') }}
    </Button>
  </div>
</template>
