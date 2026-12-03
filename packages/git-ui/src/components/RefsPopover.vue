<script setup lang="ts">
/** Four tabs over one `ToggleGroup`; `pickerModel.ts` owns the fold, this renders and owns
 * ref-scoped writes. */
import type { StashEntry } from '@kira/git-ipc';
import CodiconIcon from '@theme/CodiconIcon.vue';
import AttributeTooltip from '@theme/components/AttributeTooltip.vue';
import PickerTrigger from '@theme/components/PickerTrigger.vue';
import SearchField from '@theme/components/SearchField.vue';
import SecondaryTabs from '@theme/components/SecondaryTabs.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import {
  Popover,
  PopoverAnchor,
  PopoverBar,
  PopoverContent,
  PopoverTrigger,
} from '@theme/components/ui/popover';
import { type MessageKey, t } from '@theme/i18n';
import { rowMeta } from '@theme/lib/rowVariants';
import { useEventListener, useFocus } from '@vueuse/core';
import { useCappedList } from '@workbench/behaviour/cappedList';
import { useListNavigation } from '@workbench/behaviour/listNavigation';
import ShowMoreButton from '@workbench/components/ShowMoreButton.vue';
import { type MenuItem, useContextMenuStore } from '@workbench/state/contextMenu';
import { computed, provide, ref, useTemplateRef, watch } from 'vue';
import { PICKER_TAB_ICONS } from '../icons/index.ts';
import {
  filterPickerInput,
  orderTab,
  type PickerInput,
  type PickerList,
  type PickerTab,
  pickerRowIds,
} from '../lib/pickerModel.ts';
import { PICKER_FOCUS_ROW } from '../lib/pickerNav.ts';
import { REF_LIST_SECTION_CAP } from '../lib/refListModel.ts';
import { remoteNamesFrom } from '../lib/rowMenuModel.ts';
import { shaLabel } from '../lib/text.ts';
import { useFieldFocus } from '../lib/useFieldFocus.ts';
import type { ChangeRequestState } from '../state/changeRequests.ts';
import type { OpsState } from '../state/ops.ts';
import type { RefsState } from '../state/refs.ts';
import type { StashState } from '../state/stash.ts';
import type { WorktreeCreateSeed, WorktreeState } from '../state/worktrees.ts';
import RefsPopoverBranches from './RefsPopoverBranches.vue';
import StashList from './StashList.vue';
import TagList from './TagList.vue';
import WorktreeList from './WorktreeList.vue';

const props = defineProps<{
  refs: RefsState;
  ops: OpsState;
  stash: StashState;
  worktrees: WorktreeState;
  /** Optional, so a caller with nothing to show gets a badge-free picker. */
  changeRequests?: ChangeRequestState;
  openChangeRequest: (number: number) => void;
}>();

/** Bubbled from `StashList.vue`; `App.vue` owns the branch-mode dialog. */
const emit = defineEmits<{
  (e: 'branchFromStash', entry: StashEntry): void;
  (e: 'switchWorktree', path: string): void;
  /** `undefined` from the worktree create button, a seed from a "Create worktree here…" row
   * action. */
  (e: 'createWorktree', seed?: WorktreeCreateSeed): void;
}>();

const TAB_LABELS: Readonly<Record<PickerTab, MessageKey>> = {
  branches: 'common.module.branches.label',
  tags: 'git.tag.list.label',
  stashes: 'git.stash.list.label',
  worktrees: 'common.module.worktrees.label',
};

const TAB_FILTER_PLACEHOLDERS: Readonly<Record<PickerTab, MessageKey>> = {
  branches: 'git.picker.filterBranches.placeholder',
  tags: 'git.picker.filterTags.placeholder',
  stashes: 'git.picker.filterStashes.placeholder',
  worktrees: 'git.picker.filterWorktrees.placeholder',
};

const isOpen = ref(false);
const triggerEl = useTemplateRef<{ $el: HTMLElement }>('triggerEl');
const { focused: triggerFocused } = useFocus(computed(() => triggerEl.value?.$el));
function focusTrigger(): void {
  triggerFocused.value = true;
}
const filterEl = useTemplateRef<{ $el: Element }>('filterEl');
const focusFilter = useFieldFocus(filterEl);
const filter = ref('');
const activeTab = ref<PickerTab>('branches');
// `undefined` until an arrow key, then `activeRowId` falls back to the first enabled row.
const focusedRowId = ref<string | null>(null);

const triggerLabel = computed(() => {
  const head = props.refs.head.value;
  if (!head) return '…';
  if (head.kind === 'branch') return head.name;
  if (head.kind === 'unborn') return t('git.picker.unborn.label', { name: head.name });
  return shaLabel(head.sha);
});

const pickerInput = computed<PickerInput>(() => ({
  branches: props.refs.branches.value,
  remoteBranches: props.refs.remoteBranches.value,
  tags: props.refs.tags.value,
  stashes: props.stash.entries.value,
  worktrees: props.worktrees.entries.value,
}));

// Two computeds so a tab switch never reruns the expensive filter fold.
const filteredPicker = computed(() => filterPickerInput(pickerInput.value, filter.value));
const ordered = computed(() => orderTab(filteredPicker.value, activeTab.value));

// Per-list "Show 50 more" cap; reset on close and filter change, never persisted.
const caps = {
  branchesLocal: useCappedList(() => ordered.value.branchesLocal, REF_LIST_SECTION_CAP),
  branchesRemote: useCappedList(() => ordered.value.branchesRemote, REF_LIST_SECTION_CAP),
  tags: useCappedList(() => ordered.value.tags, REF_LIST_SECTION_CAP),
  stashStack: useCappedList(() => ordered.value.stashStack, REF_LIST_SECTION_CAP),
  worktrees: useCappedList(() => ordered.value.worktrees, REF_LIST_SECTION_CAP),
};

function resetCaps(): void {
  for (const cap of Object.values(caps)) cap.reset();
}

function sectionOf<T>(cap: {
  visible: { value: readonly T[] };
  hiddenCount: { value: number };
}): PickerList<T> {
  return { visible: cap.visible.value, hiddenCount: cap.hiddenCount.value };
}

const model = computed(() => {
  const lists = {
    branchesLocal: sectionOf(caps.branchesLocal),
    branchesRemote: sectionOf(caps.branchesRemote),
    tags: sectionOf(caps.tags),
    stashStack: sectionOf(caps.stashStack),
    worktrees: sectionOf(caps.worktrees),
  };
  return {
    ...lists,
    counts: filteredPicker.value.counts,
    rowIds: pickerRowIds(activeTab.value, {
      branchesLocal: lists.branchesLocal.visible,
      branchesRemote: lists.branchesRemote.visible,
      tags: lists.tags.visible,
      stashStack: lists.stashStack.visible,
      worktrees: lists.worktrees.visible,
    }),
  };
});

watch(filter, resetCaps);

// Rows live in child lists, so the stop is tracked from `focusin` on the shared container.
// `branch-row`/`branch-row-main` stay as query hooks.
const rowsScrollEl = ref<HTMLElement | null>(null);
type PickerRow = (typeof model.value.rowIds)[number];

const activeRowId = computed<string | undefined>(() => {
  const rows = model.value.rowIds;
  if (focusedRowId.value !== null && rows.some((r) => r.id === focusedRowId.value)) {
    return focusedRowId.value;
  }
  return rows.find((r) => !r.disabled)?.id;
});

function rowEl(id: string): HTMLElement | null {
  return (
    rowsScrollEl.value?.querySelector<HTMLElement>(`[data-row-id="${CSS.escape(id)}"]`) ?? null
  );
}

const nav = useListNavigation<PickerRow>({
  container: rowsScrollEl,
  items: () => model.value.rowIds,
  key: (row) => row.id,
  isDisabled: (row) => row.disabled,
  activeKey: focusedRowId,
  rowSelector: (key) => `[data-row-id="${CSS.escape(key)}"]`,
  // Worktree rows have no main button.
  onOpen: (row) =>
    rowEl(row.id)?.querySelector<HTMLElement>('[data-testid="branch-row-main"]')?.click(),
  onMenu: (row) =>
    rowEl(row.id)?.querySelector<HTMLElement>('[data-testid="row-actions"]')?.click(),
  onExitTop: () => focusFilter(),
});

useEventListener(rowsScrollEl, 'focusin', (event: FocusEvent) => {
  const id = (event.target as HTMLElement).closest<HTMLElement>('[data-row-id]')?.dataset.rowId;
  if (id !== undefined) focusedRowId.value = id;
});

provide(PICKER_FOCUS_ROW, (rowId: string) => void nav.focusKey(rowId));

const contextMenuStore = useContextMenuStore();

/** The row becomes the roving stop and takes focus, then the menu opens. */
function openRowContextMenu(event: MouseEvent, items: MenuItem[], rowId: string): void {
  const item = model.value.rowIds.find((r) => r.id === rowId);
  if (item === undefined) contextMenuStore.openContextMenu(event, items);
  else nav.contextMenu(item, event, items);
}

/** `ArrowDown` from the filter box moves into the list. */
function onFilterDown(event: KeyboardEvent): void {
  const first = model.value.rowIds.find((row) => !row.disabled);
  if (first === undefined) return;
  event.preventDefault();
  void nav.focusKey(first.id);
}

// Same shape as KuiSegmentedOption, inlined instead of imported.
interface PickerTabOption {
  readonly id: PickerTab;
  readonly icon: string;
  readonly label: string;
  readonly badge: number;
}

const tabOptions = computed<readonly PickerTabOption[]>(() => [
  {
    id: 'branches',
    icon: PICKER_TAB_ICONS.branches,
    label: t(TAB_LABELS.branches),
    badge: model.value.counts.branches,
  },
  {
    id: 'tags',
    icon: PICKER_TAB_ICONS.tags,
    label: t(TAB_LABELS.tags),
    badge: model.value.counts.tags,
  },
  {
    id: 'stashes',
    icon: PICKER_TAB_ICONS.stashes,
    label: t(TAB_LABELS.stashes),
    badge: model.value.counts.stashes,
  },
  {
    id: 'worktrees',
    icon: PICKER_TAB_ICONS.worktrees,
    label: t(TAB_LABELS.worktrees),
    badge: model.value.counts.worktrees,
  },
]);
const tabItems = computed(() =>
  tabOptions.value.map((tab) => ({
    value: tab.id,
    label: tab.label,
    icon: tab.icon,
    count: tab.badge,
    tooltip: tab.label,
  })),
);

const knownRemotes = computed(() =>
  remoteNamesFrom(props.refs.remoteBranches.value.map((row) => row.shortName)),
);

// Resets run from the Popover's `@update:open(false)`: trigger click, Escape, outside click or
// `close()`.
function close(): void {
  isOpen.value = false;
  filter.value = '';
  resetCaps();
}

// `tab` omitted keeps the last tab.
function open(tab?: PickerTab): void {
  if (tab !== undefined) activeTab.value = tab;
  isOpen.value = true;
}
defineExpose({ open });

/** Filter focus lives in `onOpenAutoFocus` so both routes share it. */
function onOpenChange(value: boolean): void {
  if (value) isOpen.value = true;
  else close();
}

/** `preventDefault()` skips reka's default first-focusable. */
function onOpenAutoFocus(e: Event): void {
  e.preventDefault();
  focusFilter();
}

/** reka's close-auto-focus fires after the exit animation and could steal focus from the dialog
 * `runCheckout` opened. */
let suppressCloseAutoFocus = false;
function onCloseAutoFocus(e: Event): void {
  if (!suppressCloseAutoFocus) return;
  e.preventDefault();
  suppressCloseAutoFocus = false;
}

/** `close()` unmounts the focused row button, so focus the trigger first or the dialog's
 * focus-return lands on `<body>`. */
function closeForCheckout(): void {
  focusTrigger();
  suppressCloseAutoFocus = true;
  close();
}

// Warm PR records only for visible Branches-tab rows: warming the full list fanned out hundreds of
// host calls and tripped the rate-limit breaker.
const visibleBranchNames = computed<readonly string[]>(() => {
  if (!isOpen.value) return [];
  return [
    ...model.value.branchesLocal.visible.map((r) => r.shortName),
    ...model.value.branchesRemote.visible.map((r) => r.shortName),
  ];
});
watch(visibleBranchNames, (names) => {
  if (names.length === 0 || !props.changeRequests) return;
  void props.changeRequests.ensureSnapshot(names);
});
</script>

<template>
  <div class="relative">
    <Popover :open="isOpen" modal @update:open="onOpenChange">
      <PopoverAnchor as-child>
        <TextTooltip :text="triggerLabel">
          <PopoverTrigger as-child>
            <PickerTrigger
              data-testid="branch-trigger"
              ref="triggerEl"
              size="kira"
              class="max-w-50"
              :label="triggerLabel"
            >
              <template #leading><CodiconIcon name="git-branch" :size="13" /></template>
            </PickerTrigger>
          </PopoverTrigger>
        </TextTooltip>
      </PopoverAnchor>

      <PopoverContent
        align="start"
        flush
        class="w-96"
        :aria-label="t('git.picker.region.aria', { tab: t(TAB_LABELS[activeTab]) })"
        @open-auto-focus="onOpenAutoFocus"
        @close-auto-focus="onCloseAutoFocus"
      >
        <div
          class="flex flex-col min-h-0 max-h-[min(520px,var(--reka-popover-content-available-height))]"
        >
          <PopoverBar>
            <SecondaryTabs
              data-testid="branch-tabs"
              class="w-full"
              :aria-label="t('git.picker.sections.aria')"
              :model-value="activeTab"
              :items="tabItems"
              @update:model-value="(v) => (activeTab = v as PickerTab)"
            >
              <template #item="{ item }">
                <CodiconIcon :name="item.icon ?? ''" :size="13" />
                <span class="sr-only">{{ item.label }}</span>
                <span :class="rowMeta" data-testid="picker-tab-badge">{{ item.count }}</span>
              </template>
            </SecondaryTabs>
          </PopoverBar>

          <PopoverBar>
            <SearchField
              ref="filterEl"
              v-model="filter"
              :placeholder="t(TAB_FILTER_PLACEHOLDERS[activeTab])"
              :aria-label="t(TAB_FILTER_PLACEHOLDERS[activeTab])"
              @keydown.down="onFilterDown"
            />
          </PopoverBar>

          <div
            ref="rowsScrollEl"
            class="overflow-y-auto min-h-0"
            :aria-label="t(TAB_LABELS[activeTab])"
          >
            <AttributeTooltip :container="rowsScrollEl" />
            <RefsPopoverBranches
              v-if="activeTab === 'branches'"
              :refs="refs"
              :ops="ops"
              :change-requests="changeRequests"
              :open-change-request="openChangeRequest"
              :local-section="model.branchesLocal"
              :remote-section="model.branchesRemote"
              :active-row-id="activeRowId"
              :close-for-checkout="closeForCheckout"
              :open-context-menu="openRowContextMenu"
              @create-worktree="(seed) => emit('createWorktree', seed)"
            >
              <template #local-more>
                <ShowMoreButton
                  :step="REF_LIST_SECTION_CAP"
                  :hidden-count="model.branchesLocal.hiddenCount"
                  @click="caps.branchesLocal.showMore()"
                />
              </template>
              <template #remote-more>
                <ShowMoreButton
                  :step="REF_LIST_SECTION_CAP"
                  :hidden-count="model.branchesRemote.hiddenCount"
                  @click="caps.branchesRemote.showMore()"
                />
              </template>
            </RefsPopoverBranches>

            <template v-else-if="activeTab === 'tags'">
              <TagList
                :section="model.tags"
                :ops="ops"
                :known-remotes="knownRemotes"
                :in-progress="ops.statusSummary.value?.inProgress ?? null"
                :focused-row-id="activeRowId"
                @checkedOut="close"
              />
              <ShowMoreButton
                :step="REF_LIST_SECTION_CAP"
                :hidden-count="model.tags.hiddenCount"
                @click="caps.tags.showMore()"
              />
            </template>

            <template v-else-if="activeTab === 'stashes'">
              <StashList
                :section="model.stashStack"
                :stash="stash"
                :ops="ops"
                :in-progress="ops.statusSummary.value?.inProgress ?? null"
                :current-branch="refs.currentBranchName.value ?? null"
                :focused-row-id="activeRowId"
                @branchFromStash="(entry) => emit('branchFromStash', entry)"
                @selected="closeForCheckout"
              />
              <ShowMoreButton
                :step="REF_LIST_SECTION_CAP"
                :hidden-count="model.stashStack.hiddenCount"
                @click="caps.stashStack.showMore()"
              />
            </template>

            <template v-else-if="activeTab === 'worktrees'">
              <WorktreeList
                :section="model.worktrees"
                :worktrees="worktrees"
                :ops="ops"
                :focused-row-id="activeRowId"
                @switchWorktree="(path) => emit('switchWorktree', path)"
                @createWorktree="emit('createWorktree')"
              />
              <ShowMoreButton
                :step="REF_LIST_SECTION_CAP"
                :hidden-count="model.worktrees.hiddenCount"
                @click="caps.worktrees.showMore()"
              />
            </template>
          </div>
        </div>
      </PopoverContent>
    </Popover>
  </div>
</template>
