<script setup lang="ts">
import { httpMethodToken } from '@shared/domain/http';
import CodiconIcon from '@theme/CodiconIcon.vue';
import HighlightedText from '@theme/components/HighlightedText.vue';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { Badge } from '@theme/components/ui/badge';
import { t } from '@theme/i18n';
import { dropIndicator } from '@theme/lib/frames';
import { rowIndent, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { methodTextClass } from '@theme/methodColor';
import { splitMatches } from '@workbench/behaviour/match';
import { SORTABLE_GHOST_CLASS } from '@workbench/behaviour/sortableReorder';
import InlineEditInput from '@workbench/components/InlineEditInput.vue';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import { computed, type HTMLAttributes } from 'vue';
import type { DropZone } from './collectionDrop';
import { type CollectionRowVm, useCollectionsStore } from './state/collections';

// Same rowIndent, roving tabindex and twisty as project/TreeRow.vue, but `http/**` may not import
// `project/**`; adds a method chip and inline rename.
const props = withDefaults(
  defineProps<{
    row: CollectionRowVm;
    selected: boolean;
    /** The roving stop: the one row with tabindex 0, whether or not more rows are selected. */
    focused?: boolean;
    /** The tree's one tab stop when no row is focused. */
    tabbable?: boolean;
    sticky?: boolean;
    /** Part of the set being dragged. */
    dragging?: boolean;
    /** Where the drag would land relative to this row. */
    dropZone?: DropZone | null;
    class?: HTMLAttributes['class'];
  }>(),
  { sticky: false, tabbable: false, focused: false, dragging: false, dropZone: null },
);

// A pinned band row needs an opaque background; selected still wins.
const stickyClass = computed(() => (props.sticky && !props.selected ? 'bg-bg' : undefined));

const emit = defineEmits<{
  select: [row: CollectionRowVm, event?: MouseEvent];
  toggle: [row: CollectionRowVm];
  open: [row: CollectionRowVm];
  contextmenu: [row: CollectionRowVm, event: MouseEvent];
  rename: [row: CollectionRowVm, name: string];
  cancelRename: [];
}>();

const collectionsStore = useCollectionsStore();

// A collection is a library; a folder flips with its expand state. A request gets no icon: the
// method chip is its identity.
const icon = computed(() => {
  if (props.row.kind === 'collection') return 'folder-library';
  return props.row.expanded ? 'folder-opened' : 'folder';
});

const renaming = computed(() => collectionsStore.renamingKey === props.row.key);

// A URL-only match leaves the name unsplit: the URL is searched, not shown.
const parts = computed(() =>
  props.row.matched ? splitMatches(props.row.name, collectionsStore.activeSearchQuery) : [],
);

function onTwistyClick(): void {
  emit('toggle', props.row);
}

// A focused row is the roving stop, so Shift+F10 and arrows act on it. Mouse-press focus is the
// click's to handle.
let pressed = false;
function onMouseDown(): void {
  pressed = true;
}
function onMouseUp(): void {
  pressed = false;
}
function onClick(event: MouseEvent): void {
  pressed = false;
  emit('select', props.row, event);
}
function onFocus(): void {
  const byMouse = pressed;
  pressed = false;
  if (!byMouse && !props.sticky && !props.selected) emit('select', props.row);
}

// useListNavigation claims Enter and arrows; Space mirrors a single click.
function onKeydown(e: KeyboardEvent): void {
  if (e.key === ' ') {
    e.preventDefault();
    emit('select', props.row);
  }
}
</script>

<template>
  <div
    :class="
      cn(
        rowVariants({ layout: 'tree', selected }),
        'h-row',
        stickyClass,
        dragging && SORTABLE_GHOST_CLASS,
        dropZone === 'into' && 'ring-1 ring-inset ring-select-edge bg-field',
        props.class,
      )
    "
    :style="rowIndent(row.depth)"
    :data-testid="sticky ? 'collection-sticky-row' : 'collection-row'"
    :data-kind="row.kind"
    :data-id="row.id"
    :data-depth="row.depth"
    role="treeitem"
    :aria-level="row.depth + 1"
    :aria-expanded="row.hasChildren ? row.expanded : undefined"
    :aria-selected="selected"
    :data-key="row.key"
    :data-drop-zone="dropZone ?? undefined"
    :tabindex="sticky ? -1 : focused || tabbable ? 0 : -1"
    @mousedown="onMouseDown"
    @mouseup="onMouseUp"
    @click="onClick"
    @dblclick="emit('open', row)"
    @focus="onFocus"
    @keydown="onKeydown"
    @contextmenu.prevent.stop="emit('contextmenu', row, $event)"
  >
    <div
      v-if="dropZone === 'before' || dropZone === 'after'"
      aria-hidden="true"
      data-testid="tree-drop-indicator"
      :data-zone="dropZone"
      :class="cn(dropIndicator, dropZone === 'before' ? 'top-0' : 'bottom-0')"
    />

    <!-- Same reasoning as project/TreeRow.vue's twisty: its entire meaning is drawn by the
         chevron direction, so no tooltip, but :aria-label stays so it isn't nameless. -->
    <TreeTwisty :expanded="row.expanded" :has-children="row.hasChildren" @toggle="onTwistyClick" />

    <!-- Fixed width so every row's name starts at the same x; a ragged edge makes a long list -->
    <!-- hard to scan. -->
    <Badge
      v-if="row.kind === 'request' && row.protocol === 'grpc'"
      class="w-14 shrink-0 overflow-hidden text-center text-ellipsis text-kira-sm"
      variant="chip"
      data
      :class="methodTextClass('other')"
      data-testid="grpc-collection-chip"
    >
      {{ t('studio.common.grpc.label') }}
    </Badge>
    <Badge
      v-else-if="row.kind === 'request'"
      variant="chip"
      data
      class="method w-14 shrink-0 overflow-hidden text-center text-ellipsis text-kira-sm"
      :class="methodTextClass(httpMethodToken(row.method))"
      >{{
        row.method
      }}</Badge
    >
    <CodiconIcon v-else :name="icon" :size="13" class="shrink-0 text-muted-foreground" />

    <!-- Inline rename is the naming step for all three creation paths, so no prompt dialog is -->
    <!-- needed; it models VS Code's explorer. -->
    <InlineEditInput
      v-if="renaming"
      :name="row.name"
      :label="t('common.field.name.label')"
      data-testid="collection-rename-input"
      @commit="(name) => emit('rename', row, name)"
      @cancel="emit('cancelRename')"
    />
    <span v-else class="min-w-0">
      <TruncatedText :text="row.url || row.name">
        <HighlightedText v-if="parts.length > 0" :parts="parts" />
        <template v-else>{{ row.name }}</template>
      </TruncatedText>
    </span>
  </div>
</template>
