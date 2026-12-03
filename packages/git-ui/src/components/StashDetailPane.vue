<script setup lang="ts">
import type { CommitStore } from '@kira/git-core';
import { shortSha } from '@kira/git-core';
import EmptyState from '@theme/components/EmptyState.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { formatAbsoluteUtc, formatAgeCompact } from '@workbench/behaviour/format';
/** Loads `stash.show` into `FileTree.vue`, keyed off `StashState`: a stash lacks `CommitDetail`'s shape, so
 *  `CommitMeta.vue` is not reused. A stash's `-u` files live only in its third parent (`entry.untrackedSha`, no
 *  `baseSha`): `editor.openDiff`'s `fallbackSha` carries it and the host retries against it. */
import Identifier from '@workbench/components/Identifier.vue';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed } from 'vue';
import { openFileAnnounced } from '../lib/openFileAnnounced.ts';
import type { DetailActions } from '../state/detailActions.ts';
import type { StashState } from '../state/stash.ts';
import FileTree from './FileTree.vue';

const props = defineProps<{
  stash: StashState;
  store: CommitStore;
  actions: DetailActions;
}>();

const entry = computed(() => props.stash.selected.value);
const files = computed(() => props.stash.changes.value ?? []);
/** Single-element so `FileTree.vue`'s merge-parent picker never shows (the graph truncates a stash's parents to
 *  `[baseSha]`). */
const parents = computed(() => (entry.value ? [entry.value.baseSha] : []));

/** As `DetailPane.vue`'s `onOpenFile` plus `fallbackSha` (`entry.untrackedSha`) for untracked files. */
function onOpenFile(index: number, pinned: boolean): void {
  const file = files.value[index];
  const current = entry.value;
  if (!file || !current) return;
  openFileAnnounced(props.actions, file.path, () =>
    props.actions.openInEditor({
      sha: current.sha,
      path: file.path,
      originalPath: file.originalPath,
      parentIndex: 0,
      pinned,
      ...(current.untrackedSha !== undefined ? { fallbackSha: current.untrackedSha } : {}),
    }),
  );
}
</script>

<template>
  <div class="flex flex-col min-h-0 h-full">
    <Alert v-if="stash.error.value" variant="error" strip>
      <AlertDescription>{{
        t('git.stash.loadError.error', { error: stash.error.value })
      }}</AlertDescription>
    </Alert>

    <template v-if="entry">
      <ViewToolbar data-testid="detail-head">
        <span class="min-w-0 text-kira-md text-fg"><TruncatedText :text="entry.message" /></span>
        <Badge><Identifier :value="entry.baseSha" :short="shortSha" /></Badge>
        <Badge v-if="entry.includedUntracked">{{ t('git.stash.untracked.example') }}</Badge>
        <TextTooltip :text="formatAbsoluteUtc(entry.timestamp)">
          <span class="shrink-0 text-kira-sm text-subtle">{{
            formatAgeCompact(entry.timestamp)
          }}</span>
        </TextTooltip>
      </ViewToolbar>
      <FileTree
        class="flex-auto min-h-0"
        :files="files"
        :selected-file="stash.selectedFile.value"
        :list-mode="stash.listMode.value"
        :filter="stash.filter.value"
        :parents="parents"
        :parent-index="0"
        :store="store"
        :actions="actions"
        @select-file="stash.selectFile($event)"
        @open-file="onOpenFile"
        @update:list-mode="stash.setListMode($event)"
        @update:filter="stash.setFilter($event)"
      />
    </template>

    <EmptyState v-else-if="!stash.error.value" loading :title="t('common.state.loading.loading')" />
  </div>
</template>
