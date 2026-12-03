<script setup lang="ts">
import type { CommitStore } from '@kira/git-core';
/**
 * The file tree, its tree/flat toggle, filter box and merge parent selector. Row placement is
 * `fileTreeModel.ts`'s job and the row window `useFileTreeRows.ts`'s; this file renders. One anatomy
 * for every mount (`DetailPane.vue`, `StashDetailPane.vue`, `ReviewFilesPane.vue`,
 * `ReviewCommitRow.vue`): review row geometry, dimmed flat-mode directory suffix, right-click "Copy path".
 */
import type { FileChange, ReviewFileStatus } from '@kira/git-ipc';
import CodiconIcon from '@theme/CodiconIcon.vue';
import AttributeTooltip from '@theme/components/AttributeTooltip.vue';
import StatusDot from '@theme/components/StatusDot.vue';
import { Checkbox } from '@theme/components/ui/checkbox';
import { t } from '@theme/i18n';
import { rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { useCappedList } from '@workbench/behaviour/cappedList';
import { useListNavigation } from '@workbench/behaviour/listNavigation';
import { usePanelHeaderSearch } from '@workbench/behaviour/panelSearch';
import { VIRTUAL_ROW_CLASS } from '@workbench/behaviour/virtualRows';
import { errorText } from '@workbench/bridge/codedError';
import ShowMoreButton from '@workbench/components/ShowMoreButton.vue';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import { useContextMenuStore } from '@workbench/state/contextMenu';
import { computed, ref, watch } from 'vue';
import { setiIconFor } from '../icons/setiFileIcon.ts';
import {
  buildFileTree,
  FILE_TREE_PAGE_SIZE,
  filterFiles,
  renameDisplay,
  STATUS_COLOR_CLASS,
  STATUS_LETTERS,
} from '../lib/fileTreeModel.ts';
import { buildFolderReview, folderToggle } from '../lib/folderReview.ts';
import { sectionsToMenuItems } from '../lib/menuModel.ts';
import {
  checkboxState,
  nameTone,
  type ReviewAttention,
  reviewAttention,
  toggleTitleKey,
} from '../lib/reviewAttention.ts';
import { buildFileRowMenu } from '../lib/rowMenuModel.ts';
import { type KeyedRow, useFileTreeRowList, useFileTreeWindow } from '../lib/useFileTreeRows.ts';
import { useRevealSelectedFile } from '../lib/useRevealSelectedFile.ts';
import type { FileListMode } from '../state/detail.ts';
import type { DetailActions } from '../state/detailActions.ts';
import FileTreeToolbar from './FileTreeToolbar.vue';

const props = defineProps<{
  files: readonly FileChange[];
  selectedFile: number;
  listMode: FileListMode;
  filter: string;
  parents: readonly string[];
  parentIndex: number;
  store: CommitStore;
  actions: DetailActions;
  /** Review Files pane only: view-state key of the tree scroll. */
  keepScroll?: string | null;
  /** The commit these files belong to — enables the row menu's "Go to file"
   *  (`actions.goToFile({ rev: sha, path, line: 1 })`). Absent
   *  renders byte-identically: the item does not appear, the same "absent, not disabled"
   *  convention `reviewStates` above already uses. */
  sha?: string;
  /** The review sidebar's Files pane only — a per-path reviewed status, keyed by
   *  `FileChange.path`. Absent (the default, every other caller of this component) renders
   *  byte-identically to before this prop existed: no checkbox, no badge, nothing —
   *  `DetailPane.vue` and `StashDetailPane.vue` are provably unaffected. */
  reviewStates?: ReadonlyMap<string, ReviewFileStatus>;
  /** Whether this instance renders its own filter/list-mode toolbar. `false` when a panel above owns
   *  one for several trees (the review sidebar); `DetailPane.vue` leaves it unset. A layout fact,
   *  not an anatomy fork: the toolbar belongs to whichever owns it. */
  showToolbar?: boolean; // default true
  /** Renders the first `FILE_TREE_PAGE_SIZE` rows plus a "Show more" row instead of a virtual
   *  window: for a mount whose parent has no bounded height (an expanded review commit row). */
  capped?: boolean;
}>();

const emit = defineEmits<{
  /** The file cursor moved (click, arrow-key nav, directory toggle). A selection signal only: no
   *  caller may infer that anything opened. `DetailPane.vue`/`StashDetailPane.vue` forward it to
   *  `selectFile`, which only moves the highlight. */
  (e: 'selectFile', fileIndex: number): void;
  /** A file row was opened: click or arrow-key move (`pinned: false`, preview-tab convention, the next
   *  such open replaces it) or double click/`Enter` (`pinned: true`, a permanent tab). Paired with a
   *  `selectFile` for the same `fileIndex` when it comes from `selectRow`; double click/`Enter` fires
   *  alone, the row already being selected. */
  (e: 'openFile', fileIndex: number, pinned: boolean): void;
  (e: 'update:listMode', mode: FileListMode): void;
  (e: 'update:filter', text: string): void;
  (e: 'update:parentIndex', index: number): void;
  /** The reviewed checkbox's click: toggles path between fully reviewed and unreviewed (file level;
   *  per-range toggling lives in the native diff editor). Never emitted when reviewStates is absent. */
  (e: 'toggleReviewed', path: string): void;
  /** A directory checkbox's click: the files under it that change, and the state to set. */
  (e: 'toggleReviewedFolder', paths: string[], reviewed: boolean): void;
}>();

const filterInput = ref(props.filter);
watch(
  () => props.filter,
  (value) => {
    filterInput.value = value;
  },
);
function onFilterInput(value: string): void {
  filterInput.value = value;
  emit('update:filter', value);
}

const collapsedDirs = ref<Set<string>>(new Set());
function isExpanded(path: string): boolean {
  return !collapsedDirs.value.has(path);
}
function toggleDir(path: string): void {
  const next = new Set(collapsedDirs.value);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  collapsedDirs.value = next;
}
function expandDir(path: string): void {
  if (!collapsedDirs.value.has(path)) return;
  const next = new Set(collapsedDirs.value);
  next.delete(path);
  collapsedDirs.value = next;
}
function collapseDir(path: string): void {
  if (collapsedDirs.value.has(path)) return;
  const next = new Set(collapsedDirs.value);
  next.add(path);
  collapsedDirs.value = next;
}

const indexed = computed(() => filterFiles(props.files, props.filter));

// `tree` depends only on `indexed` (the files/filter),
// never on `collapsedDirs` — split out from `rows` so toggling a single twisty re-runs only the
// cheap flatten below, not buildFileTree's own full O(n log n) fold (a fresh DirBuilder Map per
// directory, a sort at every level, a fresh node object per file) over every file in the commit.
const tree = computed(() => buildFileTree(indexed.value));

const rows = useFileTreeRowList({
  indexed,
  tree,
  listMode: () => props.listMode,
  isExpanded,
});
/** Render cap, used by the `capped` mount only; a fresh file list gets the first page again. */
const cap = useCappedList(rows, FILE_TREE_PAGE_SIZE);
watch(() => props.files, cap.reset);
const treeEl = ref<HTMLDivElement | null>(null);
const {
  navRows,
  renderRows,
  hiddenCount,
  totalSize,
  onScroll,
  virtualItems,
  revealKey,
  revealRow,
} = useFileTreeWindow({
  rows,
  cap,
  capped: () => props.capped === true,
  keepScroll: () => props.keepScroll ?? null,
  treeEl,
});
const rootEl = ref<HTMLElement | null>(null);
const activeKey = ref<string | null>(null);

// Type to search: a printable key on the tree redirects into the filter field.
usePanelHeaderSearch(rootEl, {
  stateKey: null,
  searchable: () => props.showToolbar !== false,
  getSearch: () => filterInput.value,
  setSearch: onFilterInput,
  searchTestid: 'file-filter',
});

/** Keeps the keyboard cursor in step with `selectedFile` however it changed — a mouse click on a
 *  row (handled locally, below), or `selectedFile` being driven from outside this component
 *  entirely (a parent-commit pick, a repo refresh re-resolving a selection). A `selectedFile` the
 *  current filter/list-mode has hidden leaves the cursor where it was. */
watch(
  [() => props.selectedFile, navRows],
  ([selectedFile]) => {
    const rowsNow = navRows.value;
    const selected = rowsNow.find(
      (row) => row.kind === 'file' && row.node.fileIndex === selectedFile,
    );
    if (selected) activeKey.value = rowKey(selected);
    else if (!rowsNow.some((row) => rowKey(row) === activeKey.value)) {
      activeKey.value = rowsNow[0] ? rowKey(rowsNow[0]) : null;
    }
  },
  { immediate: true },
);

const selectedPath = computed(() => props.files[props.selectedFile]?.path ?? null);
useRevealSelectedFile(selectedPath, { collapsedDirs, rows, reveal: revealRow });

/** Announces the render cap once per boundary crossing, not on every keystroke. */
let lastHiddenCount: number | undefined;
watch(
  hiddenCount,
  (hidden) => {
    if (hidden > 0 && hidden !== lastHiddenCount) {
      props.actions.announce(
        t('git.fileTree.capped.announce', {
          shown: cap.visible.value.length,
          total: rows.value.length,
        }),
      );
    }
    lastHiddenCount = hidden;
  },
  { immediate: true },
);

function rowKey(row: KeyedRow): string {
  return row.key;
}

/** Theme `rowVariants` tree layout (`data` keeps the Git graph font reaching rows); indent comes
 *  from `rowIndent`. The focus ring is `group-focus-within` (the container carries `group`) on the
 *  roving-stop row. `data-testid="file-tree-row"` is selected by several
 *  Playwright specs. */
function rowClass(row: KeyedRow): string {
  const selected = row.kind === 'file' && row.node.fileIndex === props.selectedFile;
  return cn(
    rowVariants({ layout: 'tree', selected, data: true }),
    props.capped ? '' : VIRTUAL_ROW_CLASS,
    nav.tabindexFor(rowKey(row)) === 0 ? 'group-focus-within:focus-ring' : '',
  );
}

/** Every selection change (click or arrow key) also opens the file, never pinned (preview-tab
 *  convention). Moving the cursor is "select = open a preview", expressed as a second emit; a
 *  double click/`Enter` can additionally *pin*. */
function selectRow(index: number, options: { follow?: boolean } = {}): void {
  const row = rows.value[index];
  if (!row) return;
  activeKey.value = rowKey(row);
  if (row.kind === 'directory') return;
  if (options.follow === false) return;
  emit('selectFile', row.node.fileIndex);
  emit('openFile', row.node.fileIndex, false);
}

function onRowClick(index: number): void {
  const row = rows.value[index];
  if (!row) return;
  if (row.kind === 'directory') {
    activeKey.value = rowKey(row);
    toggleDir(row.node.path);
    return;
  }
  selectRow(index);
}

/** The explicit "keep this" gesture: pins a permanent tab. Relies on the browser firing `click` first
 *  (`selectRow`): the double click opens the preview, then re-opens the same diff pinned and the host
 *  converts the preview tab instead of opening a second. No click-delay debounce, which would lag
 *  every click to serve the rarer gesture. */
function onRowDblClick(index: number): void {
  const row = rows.value[index];
  if (!row || row.kind === 'directory') return;
  emit('openFile', row.node.fileIndex, true);
}

function indexOfKey(key: string): number {
  return rows.value.findIndex((row) => row.key === key);
}

const nav = useListNavigation<KeyedRow>({
  container: treeEl,
  items: () => navRows.value,
  key: rowKey,
  activeKey,
  selectOnMove: true,
  // Arrow moves preview the file; Space acts as a click (toggle a directory, select a file).
  onSelect: (row, { reason }) => {
    const index = indexOfKey(rowKey(row));
    if (reason === 'key') onRowClick(index);
    else selectRow(index);
  },
  // Keyboard equivalent of a double click: pins, instead of re-emitting the navigational open
  // `selectRow` already fired for this row.
  onOpen: (row) => {
    if (row.kind === 'directory') toggleDir(row.node.path);
    else emit('openFile', row.node.fileIndex, true);
  },
  onMenu: (row, rect) => {
    if (row.kind === 'file') openFileMenu(rect.left, rect.bottom, row.node.change.path);
  },
  tree: {
    depth: (row) => row.depth,
    isExpanded: (row) => row.kind === 'directory' && row.expanded,
    hasChildren: (row) => row.kind === 'directory',
    expand: (row) => expandDir(row.node.path),
    collapse: (row) => collapseDir(row.node.path),
  },
  // Virtual mode: arrow keys must reach rows outside the window.
  scrollToIndex: props.capped ? undefined : (_index, key) => revealKey(key),
  rendered: () => virtualItems.value,
});

function statusLetter(change: FileChange): string {
  return STATUS_LETTERS[change.kind];
}

function statusClass(change: FileChange): string {
  return STATUS_COLOR_CLASS[change.kind];
}

/** The row's leading glyph: a per-language seti-ui icon as a CSS mask, so `background-color`
 *  colours it (see `setiFileIcon.ts` for why a mask, not inline SVG). */
function fileIconStyle(path: string): Record<string, string> {
  const icon = setiIconFor(path);
  return { maskImage: icon.maskUrl, WebkitMaskImage: icon.maskUrl, backgroundColor: icon.color };
}

function fileTitle(change: FileChange): string {
  const rename = renameDisplay(change);
  if (rename && change.similarity !== undefined) {
    return [
      t('git.fileTree.renamed.tooltip', { from: rename.from, to: rename.to }),
      t('git.fileTree.similar.tooltip', { percent: change.similarity }),
    ].join('\n');
  }
  return change.path;
}

function copyPath(path: string): void {
  props.actions.copy(path, t('git.copy.filePath.announce'));
}

// A right-click "Copy path" menu: the one copy-path affordance in every tree.
const contextMenu = useContextMenuStore();

function openFileMenu(x: number, y: number, path: string): void {
  contextMenu.openContextMenuAt(
    x,
    y,
    sectionsToMenuItems(buildFileRowMenu(props.sha !== undefined), (id) =>
      onFileMenuSelect(path, id),
    ),
  );
}

function onRowContextMenu(event: MouseEvent, row: KeyedRow, index: number): void {
  if (row.kind !== 'file') return;
  event.preventDefault();
  // Otherwise the same `contextmenu` event reaches `ReviewCommitRow.vue`'s handler (a file row can sit
  // inside an expanded review row) and its "Commit actions" menu opens underneath this one.
  event.stopPropagation();
  selectRow(index, { follow: false });
  openFileMenu(event.clientX, event.clientY, row.node.change.path);
}

// A tree row has no cursor, so "go to file" is the row's job; "go to line" is the editor's
// (`repo.goToFileFromDiff`). Announces either way: no silent failure.
async function goToFile(path: string): Promise<void> {
  const sha = props.sha;
  if (sha === undefined) return;
  try {
    const outcome = await props.actions.goToFile({ rev: sha, path, line: 1 });
    switch (outcome.kind) {
      case 'liveFile':
      case 'virtualBlob':
        props.actions.announce(t('git.fileTree.opened.announce', { path: outcome.path }));
        break;
      case 'unavailable':
        props.actions.announce(t('git.fileTree.openError.error', { path, error: outcome.reason }));
        break;
    }
  } catch (err) {
    props.actions.announce(t('git.fileTree.openError.error', { path, error: errorText(err) }));
  }
}

function onFileMenuSelect(path: string, id: string): void {
  if (id === 'copyPath') copyPath(path);
  else if (id === 'goToFile') void goToFile(path);
}

/** The directory portion of a flat-mode row's path, for the review sidebar's dimmed directory suffix;
 *  `''` for a root-level file. Tree mode never calls this: nesting already says the directory. */
function dirOf(path: string): string {
  const slash = path.lastIndexOf('/');
  return slash === -1 ? '' : path.slice(0, slash);
}

// Review accessors: the template calls them only behind `v-if="reviewStates"`.
function reviewAttentionFor(path: string): ReviewAttention {
  return reviewAttention(props.reviewStates?.get(path));
}
// One t() per attention state per render pass, never per row.
const toggleTitles = computed<Record<ReviewAttention, string>>(() => ({
  unreviewed: t(toggleTitleKey('unreviewed')),
  partial: t(toggleTitleKey('partial')),
  reviewed: t(toggleTitleKey('reviewed')),
  changed: t(toggleTitleKey('changed')),
}));
const reviewToggleTitle = (path: string): string => toggleTitles.value[reviewAttentionFor(path)];
const reviewCheckboxState = (path: string) => checkboxState(reviewAttentionFor(path));

const folderReview = computed(() => buildFolderReview(tree.value, props.reviewStates));

function folderState(path: string): boolean | 'indeterminate' {
  return folderReview.value.get(path)?.state ?? false;
}
const folderTitles = computed(() => ({
  unmark: t('common.markFolderUnreviewed.tooltip'),
  mark: t('common.markFolderReviewed.tooltip'),
}));
function folderToggleTitle(path: string): string {
  return folderState(path) === true ? folderTitles.value.unmark : folderTitles.value.mark;
}
function onToggleFolder(path: string): void {
  const folder = folderReview.value.get(path);
  if (!folder) return;
  const change = folderToggle(folder);
  emit('toggleReviewedFolder', change.paths, change.reviewed);
}
</script>

<template>
  <div ref="rootEl" class="flex flex-col min-h-0 flex-1" data-testid="file-tree">
    <!-- A comment as the root `<div>`'s template-level sibling defeats Vue's single-root detection in
         this toolchain (Vue 3.5.42 / plugin-vue 6.0.8), silently dropping every attrs-fallthrough class
         a caller passes. -->
    <!-- One hoisted AttributeTooltip for every row's data-kira-tip span; `treeEl` names whichever row
         container is mounted. -->
    <AttributeTooltip :container="treeEl" />
    <FileTreeToolbar
      :parents="parents"
      :store="store"
      :show-toolbar="showToolbar"
      :parent-index="parentIndex"
      :list-mode="listMode"
      :filter="filterInput"
      @update:parent-index="emit('update:parentIndex', $event)"
      @update:list-mode="emit('update:listMode', $event)"
      @update:filter="onFilterInput"
    />

    <div
      ref="treeEl"
      class="flex-1 min-h-0 overflow-auto group"
      :aria-label="listMode === 'tree' ? t('git.fileTree.tree.aria') : t('git.fileTree.list.aria')"
      :role="listMode === 'tree' ? 'tree' : 'listbox'"
      @scroll="onScroll"
    >
      <div
        role="presentation"
        :class="capped ? undefined : 'relative'"
        :style="capped ? undefined : { height: `${totalSize}px` }"
      >
        <template v-for="{ row, index, style } in renderRows" :key="row.key">
          <!-- biome-ignore lint/a11y/useKeyWithClickEvents: Enter and Space come from useListNavigation on the container. -->
          <!-- biome-ignore lint/a11y/noStaticElementInteractions: role is treeitem or option by listMode. -->
          <div
            data-testid="file-tree-row"
            :class="rowClass(row)"
            :data-review-state="
              reviewStates && row.kind === 'file'
                ? reviewAttentionFor(row.node.change.path)
                : undefined
            "
            :role="listMode === 'tree' ? 'treeitem' : 'option'"
            :aria-level="listMode === 'tree' ? row.depth + 1 : undefined"
            :aria-expanded="
              listMode === 'tree' && row.kind === 'directory' ? row.expanded : undefined
            "
            :aria-selected="row.kind === 'file' ? row.node.fileIndex === selectedFile : undefined"
            v-bind="nav.rowProps(rowKey(row))"
            :style="style"
            @click="onRowClick(index)"
            @dblclick="onRowDblClick(index)"
            @contextmenu="onRowContextMenu($event, row, index)"
          >
            <template v-if="row.kind === 'directory'">
              <Checkbox
                v-if="reviewStates"
                class="shrink-0"
                data-testid="review-folder-check"
                :model-value="folderState(row.node.path)"
                :aria-label="folderToggleTitle(row.node.path)"
                :data-kira-tip="folderToggleTitle(row.node.path)"
                @click.stop
                @update:model-value="() => onToggleFolder(row.node.path)"
              />
              <TreeTwisty
                :expanded="row.expanded"
                :has-children="true"
                @toggle="toggleDir(row.node.path)"
              />
              <CodiconIcon
                :name="row.expanded ? 'folder-opened' : 'folder'"
                :size="13"
                class="shrink-0 text-muted-foreground"
              />
              <span class="font-ui truncate">{{ row.node.name }}</span>
              <span class="ml-auto text-muted-foreground font-ui text-graph-sm flex gap-1">
                {{ t('common.fileCount.label', { count: row.node.fileCount }) }}
              </span>
            </template>
            <template v-else>
              <!-- Leading edge: a trailing position shifted row to row with the status column and
               crowded the scrollbar. A real Checkbox so the partial state gets `aria-checked="mixed"`;
               `.stop` (not `.prevent`: reka's control has no native default) because the server's
               answer is the control's only state (`ReviewFilesState.mark` applies `result.review`). -->
              <Checkbox
                v-if="reviewStates"
                class="shrink-0"
                :model-value="reviewCheckboxState(row.node.change.path)"
                :aria-label="reviewToggleTitle(row.node.change.path)"
                :data-kira-tip="reviewToggleTitle(row.node.change.path)"
                @click.stop
                @update:model-value="() => emit('toggleReviewed', row.node.change.path)"
              />
              <span class="size-4 shrink-0 flex items-center justify-center" aria-hidden="true">
                <span
                  class="size-3.25 mask-contain mask-no-repeat mask-center"
                  :style="fileIconStyle(row.node.path)"
                ></span>
              </span>
              <span
                class="overflow-hidden text-ellipsis"
                :class="reviewStates && nameTone(reviewAttentionFor(row.node.change.path))"
                :data-kira-tip="fileTitle(row.node.change)"
              >
                <template v-if="renameDisplay(row.node.change)">
                  {{ renameDisplay(row.node.change)?.from }}
                  <CodiconIcon name="arrow-small-right" :size="13" />
                  {{ renameDisplay(row.node.change)?.to }}
                </template>
                <template v-else>{{ row.node.name }}</template>
              </span>
              <span
                v-if="listMode === 'flat' && dirOf(row.node.path)"
                class="overflow-hidden text-ellipsis text-muted-foreground text-graph-sm"
                >{{
                  dirOf(row.node.path)
                }}</span
              >
              <span class="ml-auto flex items-center gap-1 shrink-0">
                <span
                  data-testid="file-tree-status"
                  class="min-w-[1ch] font-data text-graph-sm leading-none shrink-0"
                  :class="statusClass(row.node.change)"
                  :data-kira-tip="fileTitle(row.node.change)"
                  >{{
                    statusLetter(row.node.change)
                  }}</span
                >
              </span>
              <StatusDot
                v-if="reviewStates && reviewAttentionFor(row.node.change.path) === 'changed'"
                tone="warn"
                :data-kira-tip="t('git.review.changedSince.hint')"
                aria-hidden="true"
              />
            </template>
          </div>
        </template>
      </div>
    </div>

    <!-- Outside the tree/listbox: those roles may own only treeitems/options. -->
    <ShowMoreButton :hidden-count="hiddenCount" :step="cap.step" @click="cap.showMore" />
  </div>
</template>
