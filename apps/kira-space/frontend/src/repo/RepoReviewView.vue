<script setup lang="ts">
// The review sidebar's real mount, with RepoGraphView.vue's lifecycle (view: 'graph' there, 'review' here) and two differences: this is not a tab, and the graph-shaped `viewState` stays `NullViewStateStore`.
// A module switch unmounts the whole panel; the review's filter, selection, expanded rows and scroll survive through `keep` (the view-state store).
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

  // `review.open`'s cold-mount hand-off (hostHandlers.ts), consumed once; this component mounts exactly once per workspace, so a stale target is never re-applied.
  const target = takePendingReviewTarget(props.repoId);

  const { mount, NullViewStateStore } = await loadGitUi();
  if (!container.value) return; // unmounted while the chunk above was in flight.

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

// Fires only on workspace close (GitPanel.vue keeps this component alive with v-show for a segment switch); the transport is cached per repo workspace and outlives it (gitTransportFor, disposed by state/workspace.ts's close path).
// This view's transport is a lease: dispose() on unmount releases only this mount's subscriptions, so it cannot take the graph tab's transport down.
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
