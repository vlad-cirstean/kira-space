<script setup lang="ts">
import type { CommitStore } from '@kira/git-core';
import { TransportError } from '@kira/git-ipc';
/** Collapsed or expanded (`FileTree.vue` over this row's `DetailState`). Arrow/`Enter` toggle;
 * the context menu is copy-sha/message only. */
import InlineState from '@theme/components/InlineState.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { t } from '@theme/i18n';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { useEventListener } from '@vueuse/core';
import { formatAgeCompact } from '@workbench/behaviour/format';
import { errorText } from '@workbench/bridge/codedError';
import Identifier from '@workbench/components/Identifier.vue';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import { computed, useTemplateRef } from 'vue';
import { openAllChangesAnnounced } from '../../lib/openAllChangesAnnounced.ts';
import { buildReadOnlyRowMenu } from '../../lib/rowMenuModel.ts';
import { shaLabel } from '../../lib/text.ts';
import { useSectionMenu } from '../../lib/useSectionMenu.ts';
import type { FileListMode } from '../../state/detail.ts';
import type { DetailActions } from '../../state/detailActions.ts';
import type { ReviewExpansion } from '../../state/review.ts';
import FileTree from '../FileTree.vue';

const props = defineProps<{
  sha: string;
  store: CommitStore;
  expanded: boolean;
  expansion: ReviewExpansion | undefined;
  /** Session-level row-action bundle; reachable on collapsed rows, unlike `expansion?.actions`. */
  actions: DetailActions;
  /** Roving-tabindex cursor; `ReviewView.vue` owns which row is the cursor. */
  focused: boolean;
  /** `ReviewView.vue`'s panel-level toolbar state, forwarded to this row's `FileTree`. */
  listMode: FileListMode;
  filter: string;
}>();

const emit = defineEmits<{
  (e: 'toggle'): void;
  (e: 'focusRow'): void;
}>();

const row = computed(() => props.store.rowOfSha(props.sha));
const commit = computed(() => (row.value === -1 ? undefined : props.store.commitAt(row.value)));
const dateText = computed(() =>
  commit.value ? formatAgeCompact(commit.value.committer.timestamp) : '',
);

/** A click on the row-action cluster must not expand the row; guarded here rather than stopped
 * at each action. */
function onRowClick(event: MouseEvent): void {
  if ((event.target as Element | null)?.closest('[data-testid="review-row-actions"]')) return;
  emit('focusRow');
  emit('toggle');
}

// The row's `role="treeitem"` + `@keydown` own keyboard access, so the listener attaches
// off-template to avoid a second tab stop.
const headerEl = useTemplateRef<HTMLElement>('headerEl');
useEventListener(headerEl, 'click', onRowClick);

const rowMenu = useSectionMenu();

function onContextMenu(event: MouseEvent): void {
  emit('focusRow');
  rowMenu.openAt(event, buildReadOnlyRowMenu(), onMenuSelect);
}

// Build from `props.actions`, not `expansion?.actions` (undefined until first expansion), or Copy
// SHA/message die on never-expanded rows.
function onMenuSelect(id: string): void {
  const c = commit.value;
  if (!c) return;
  if (id === 'copySha') props.actions.copy(c.sha, t('git.copy.fullSha.announce'));
  else if (id === 'copyMessage')
    props.actions.copy(c.subject, t('git.copy.commitMessage.announce'));
}

// One awaited `openAllChanges`, not N unawaited `openInEditor`: 13 silent rejections looked like
// "shows one diff".
async function openAllChanges(): Promise<void> {
  await openAllChangesAnnounced(props.actions, {
    sha: props.sha,
    parentIndex: props.expansion?.detail.parentIndex.value,
  });
}

// A `command:` anchor is inert in a Wails WebView.
async function revealInGraph(): Promise<void> {
  try {
    const { revealed } = await props.actions.revealInGraph({ sha: props.sha });
    if (!revealed) {
      props.actions.announce(t('git.review.commit.noGraph.error'));
    }
  } catch (err) {
    // With no `app.config.errorHandler` a rejection never reached the user; `transport-closed` is
    // ignored.
    if (err instanceof TransportError && err.code === 'transport-closed') return;
    props.actions.announce(t('git.async.revealCommit.error', { error: errorText(err) }));
  }
}

function onOpenFile(index: number, pinned: boolean): void {
  const exp = props.expansion;
  const file = exp?.detail.detail.value?.files[index];
  if (!exp || !file) return;
  // A rejection (transport drop, bad host path) must not go unhandled.
  exp.actions
    .openInEditor({
      sha: props.sha,
      path: file.path,
      originalPath: file.originalPath,
      parentIndex: exp.detail.parentIndex.value,
      pinned,
    })
    .catch((err: unknown) => {
      if (err instanceof TransportError && err.code === 'transport-closed') return;
      props.actions.announce(t('git.review.commit.openFile.error', { error: errorText(err) }));
    });
}
</script>

<template>
  <div
    v-if="commit"
    class="flex flex-col group focus-visible:focus-ring"
    role="treeitem"
    :aria-expanded="expanded"
    :tabindex="focused ? 0 : -1"
    :data-testid="`review-row-${sha}`"
    @contextmenu="onContextMenu"
  >
    <!-- Only the header toggles, since a body click would bubble. Hover tint is header-scoped:
         diff-deleted-fg drops below 4.5:1 against it in dark theme. -->
    <div
      data-testid="review-row-header"
      ref="headerEl"
      :class="cn(rowVariants({ layout: 'tree' }), 'py-1 px-2 min-w-0 font-ui')"
    >
      <TreeTwisty
        :expanded="expanded"
        :has-children="true"
        @toggle="
          emit('focusRow');
          emit('toggle');
        "
      />
      <span class="flex flex-col gap-0.5 flex-1 min-w-0">
        <span class="truncate">{{ commit.subject }}</span>
        <span
          class="flex items-center gap-0.5 text-muted-foreground text-graph-sm whitespace-nowrap overflow-hidden"
        >
          <span class="overflow-hidden text-ellipsis">{{ commit.author.name }}</span>
          <span class="shrink-0" aria-hidden="true">·</span>
          <span class="overflow-hidden text-ellipsis">{{ dateText }}</span>
          <span class="shrink-0" aria-hidden="true">·</span>
          <Identifier class="shrink-0" :value="sha" :short="shaLabel" />
        </span>
      </span>
      <!-- Revealed on hover/focus-within and for the roving-focus row;
           `data-testid="review-row-actions"` is the `onRowClick` guard hook. -->
      <span
        data-testid="review-row-actions"
        :class="[
          'flex items-center gap-0.5 shrink-0',
          focused
            ? 'opacity-100'
            : 'opacity-0 group-hover:opacity-100 group-focus-within:opacity-100',
        ]"
      >
        <TooltipIconButton
          icon="diff-multiple"
          :label="t('git.commit.openAllChanges.tooltip')"
          @click="openAllChanges"
        />
        <TooltipIconButton
          icon="git-commit"
          :label="t('git.review.commit.openInGraph.tooltip')"
          @click="revealInGraph"
        />
      </span>
    </div>

    <div v-if="expanded" class="min-h-30 max-h-80 flex flex-col">
      <InlineState v-if="expansion?.detail.error.value" kind="error">
        {{ t('git.detail.loadError.error', { error: expansion.detail.error.value }) }}
      </InlineState>
      <FileTree
        v-else-if="expansion?.detail.detail.value"
        :files="expansion.detail.detail.value.files"
        :selected-file="expansion.detail.selectedFile.value"
        :list-mode="listMode"
        :filter="filter"
        :show-toolbar="false"
        capped
        :parents="expansion.detail.detail.value.parents"
        :parent-index="expansion.detail.parentIndex.value"
        :store="store"
        :actions="expansion.actions"
        @open-file="onOpenFile"
        @update:parent-index="expansion.detail.setParentIndex($event)"
      />
      <InlineState v-else kind="loading">{{ t('common.state.loading.loading') }}</InlineState>
    </div>
  </div>
</template>
