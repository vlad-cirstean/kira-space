<script setup lang="ts">
// Review sidebar mount with RepoGraphView.vue's lifecycle, but not a tab. A module switch unmounts
// the panel; filter, selection and scroll survive via `keep`.
import type { MountHandle } from '@kira/git-ui';
import EmptyState from '@theme/components/EmptyState.vue';
import { t } from '@theme/i18n';
import { useViewStateStore } from '@workbench/state/viewState';
import { onMounted, onUnmounted, ref } from 'vue';
import { useCodeReposStore } from '../state/coderepos';
import { useReviewNavigationStore } from '../state/reviewNavigation';
import { loadGitUi } from './git/gitUiModule';
import { takePendingReviewTarget } from './git/hostHandlers';
import { repoHeadOf } from './git/repoHead';
import { reviewKeepKey } from './git/reviewSession';
import { gitTransportFor } from './git/transport';

const props = defineProps<{ repoId: string }>();

const errorMessage = ref('');
const container = ref<HTMLElement | null>(null);
let handle: MountHandle | null = null;
let unregisterNavigator: (() => void) | null = null;
const navigation = useReviewNavigationStore();
const viewState = useViewStateStore();

async function mountReview(): Promise<void> {
  if (!props.repoId) {
    errorMessage.value = t('space.repo.review.noRepo.error');
    return;
  }
  if (!container.value) return; // unmounted (workspace closed) before this ran.

  // `review.open`'s cold-mount hand-off (hostHandlers.ts), consumed once; mounts once per
  // workspace, so a stale target is never re-applied.
  const target = takePendingReviewTarget(props.repoId);

  const { mount, NullViewStateStore } = await loadGitUi();
  if (!container.value) return; // unmounted while the chunk was in flight

  handle = mount(container.value, {
    transport: gitTransportFor(props.repoId),
    viewState: new NullViewStateStore(),
    view: 'review',
    keep: { state: viewState, key: reviewKeepKey(props.repoId) },
    repoHead: repoHeadOf(useCodeReposStore().codeRepoRecord(props.repoId)),
    target,
    onReviewApi: (api) => {
      unregisterNavigator?.();
      unregisterNavigator = navigation.register(props.repoId, api);
    },
  });
}

onMounted(() => void mountReview());

// Fires only on workspace close. The transport outlives it; dispose() releases only this mount's
// subscriptions.
onUnmounted(() => {
  unregisterNavigator?.();
  unregisterNavigator = null;
  handle?.unmount();
  handle = null;
});
</script>

<template>
  <div v-if="!errorMessage" ref="container" class="h-full w-full" data-testid="repo-review-host" />
  <EmptyState
    v-else
    fill
    icon="warning"
    :title="t('common.state.loadFailed.title')"
    :description="errorMessage"
  />
</template>
