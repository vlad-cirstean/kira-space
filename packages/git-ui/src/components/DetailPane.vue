<script setup lang="ts">
/**
 * Composes `CommitMeta.vue` and `FileTree.vue` over one `DetailState`. A file row's `openFile` emit
 * (click/arrow-key move previews, double click/`Enter` pins) goes straight to
 * `actions.openInEditor`; the host's diff editor shows the diff, so this pane has no diff mode.
 *
 * `CommitMeta.vue` is a single instance folding Refs/Signature/PR behind one "Show more" region,
 * so nothing renders stranded below the tree. Its root is `flex-none` with a `max-height` cap (a
 * bounded `%` of the pane's height; the cap and its `expanded` variant live in `CommitMeta.vue`,
 * which knows that state), and `<FileTree>` here is `flex-auto` and takes the remainder.
 */
import type { CommitStore } from '@kira/git-core';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert, AlertDescription } from '@theme/components/ui/alert';
import { t } from '@theme/i18n';
import { computed } from 'vue';
import { openFileAnnounced } from '../lib/openFileAnnounced.ts';
import type { ChangeRequestState } from '../state/changeRequests.ts';
import type { DetailState } from '../state/detail.ts';
import type { DetailActions } from '../state/detailActions.ts';
import CommitMeta from './CommitMeta.vue';
// A .vue default export is a *value* — the component object the template instantiates. `import
// type` erases it, and Vue then renders <FileTree> as an unknown element with nothing inside it
// (G14 F1/F3).
import FileTree from './FileTree.vue';

const props = defineProps<{
  detailState: DetailState;
  store: CommitStore;
  actions: DetailActions;
  /** Optional so a caller with nothing to show yet (mirrors `CommitGrid.vue`'s own `pr`
   *  prop) gets a detail pane with no change request row at all — `CommitMeta.vue`'s own
   *  `prDetail` computed already treats `undefined` the same as `disabled`. */
  changeRequests?: ChangeRequestState;
}>();

const detail = computed(() => props.detailState.detail.value);

/** The tree's own `openFile` emit — `props.actions.openInEditor({ sha, path,
 *  originalPath, parentIndex })`, exactly the shape D12's own plan names. `pinned` comes straight
 *  from the emit: a click/arrow-key move is `false` (navigational), a double click/`Enter` is
 *  `true`. */
function onOpenFile(index: number, pinned: boolean): void {
  const file = detail.value?.files[index];
  if (!file) return;
  openFileAnnounced(props.actions, file.path, () =>
    props.actions.openInEditor({
      sha: props.detailState.sha.value ?? '',
      path: file.path,
      originalPath: file.originalPath,
      parentIndex: props.detailState.parentIndex.value,
      pinned,
    }),
  );
}
</script>

<template>
  <div data-testid="detail-pane" class="flex flex-col min-h-0 h-full">
    <Alert v-if="detailState.error.value" variant="error" strip>
      <AlertDescription>{{
        t('git.detail.loadError.error', { error: detailState.error.value })
      }}</AlertDescription>
    </Alert>

    <template v-if="detail">
      <CommitMeta
        :detail="detail"
        :actions="actions"
        :change-request-result="changeRequests?.selected.value"
        :host="changeRequests?.host.value"
        :change-request-for-commit="
          changeRequests?.changeRequestForCommit(detailState.sha.value ?? '')
        "
      />
      <FileTree
        class="flex-auto min-h-0"
        :files="detail.files"
        :selected-file="detailState.selectedFile.value"
        :list-mode="detailState.listMode.value"
        :filter="detailState.filter.value"
        :parents="detail.parents"
        :parent-index="detailState.parentIndex.value"
        :store="store"
        :actions="actions"
        :sha="detailState.sha.value ?? undefined"
        @select-file="detailState.selectFile($event)"
        @open-file="onOpenFile"
        @update:list-mode="detailState.setListMode($event)"
        @update:filter="detailState.setFilter($event)"
        @update:parent-index="detailState.setParentIndex($event)"
      />
    </template>

    <EmptyState
      v-else-if="!detailState.error.value"
      fill
      loading
      :title="t('common.state.loading.loading')"
    />
  </div>
</template>
