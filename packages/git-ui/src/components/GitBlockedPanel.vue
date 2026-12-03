<script setup lang="ts">
/** Git too old, missing or unusable: nothing else renders ("no degraded mode"), so `App.vue` shows this in place of
 *  toolbar and list. */
import type { GitStatus } from '@kira/git-ipc';
import EmptyState from '@theme/components/EmptyState.vue';
import { computed } from 'vue';
import { STATE_ICONS } from '../icons/index.ts';
import { type BlockedGitStatus, detectPlatform, gitBlockedCopy } from '../lib/gitBlockedCopy.ts';

const props = defineProps<{ status: GitStatus }>();

const copy = computed(() => {
  if (props.status.kind === 'ok') return null;
  return gitBlockedCopy(props.status as BlockedGitStatus, detectPlatform(navigator.userAgent));
});
</script>

<template>
  <EmptyState
    v-if="copy"
    fill
    role="alert"
    :icon="STATE_ICONS.warning"
    data-testid="git-blocked-panel"
    :title="copy.title"
    :description="copy.detail"
  />
</template>
