<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
import { hostWords, type MessageParams, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
/**
 * The real shell, wiring `AppToolbar.vue`, `CommitGrid.vue` and `LoadMoreButton.vue`.
 * `chunk-source` testid stays on the list region: a real stream-chunk field with no other visible surface.
 */

import type { CommitRecord, FileChangeKind, TipRef } from '@kira/git-core';
import { describeInProgress, SETTINGS } from '@kira/git-core';
import type { StashEntry, Transport, UiActionKind } from '@kira/git-ipc';
import { TransportError } from '@kira/git-ipc';
import { Button } from '@theme/components/ui/button';
import { Popover, PopoverAnchor, PopoverContent } from '@theme/components/ui/popover';
import { ResizeHandle } from '@theme/components/ui/resizable';
import {
  onClickOutside,
  useDebounceFn,
  useDocumentVisibility,
  useEventListener,
  useResizeObserver,
  useWindowFocus,
} from '@vueuse/core';
import { useLiveRegion } from '@workbench/behaviour/liveRegion';
import { compareNatural } from '@workbench/behaviour/match';
import { TIMING } from '@workbench/behaviour/timing';
import { useContextMenuStore } from '@workbench/state/contextMenu';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { BridgeClient } from './bridge/client.ts';
// Value import: the template instantiates it. `import type` would render an unknown element, and
// biome's useImportType is off for `**/*.vue` for this false positive.
import AppToolbar from './components/AppToolbar.vue';
import CommitGrid from './components/CommitGrid.vue';
import DetailPane from './components/DetailPane.vue';
import BranchDialog from './components/dialogs/BranchDialog.vue';
import CheckoutDialog from './components/dialogs/CheckoutDialog.vue';
import ForcePushDialog from './components/dialogs/ForcePushDialog.vue';
import PostCheckoutPullDialog from './components/dialogs/PostCheckoutPullDialog.vue';
import PullDialog from './components/dialogs/PullDialog.vue';
import RenameRefDialog from './components/dialogs/RenameRefDialog.vue';
import RepoSettingsDialog from './components/dialogs/RepoSettingsDialog.vue';
import StashDialog from './components/dialogs/StashDialog.vue';
import TagDialog from './components/dialogs/TagDialog.vue';
import WorktreeDialog from './components/dialogs/WorktreeDialog.vue';
import EmptyRepositoryPanel from './components/EmptyRepositoryPanel.vue';
import FailureBanner from './components/FailureBanner.vue';
import GitBlockedPanel from './components/GitBlockedPanel.vue';
import GitViewHead, { type RepoHead } from './components/GitViewHead.vue';
import LoadMoreButton from './components/LoadMoreButton.vue';
import NoRepositoryPanel from './components/NoRepositoryPanel.vue';
// Template instantiates this; `useImportType` is off for `**/*.vue` (see AppToolbar.vue).
import SearchBox from './components/SearchBox.vue';
import StashDetailPane from './components/StashDetailPane.vue';
import UncommittedChangesStrip from './components/UncommittedChangesStrip.vue';
import WorkingDetailPane from './components/WorkingDetailPane.vue';
import { useGraphVisible } from './graphVisibility.ts';
import { localNameForRemoteBranch, remoteCheckoutTarget } from './lib/refListModel.ts';
import { buildRefMenu, buildRowMenu, buildStashMenu } from './lib/rowMenuModel.ts';
import type { SearchOption } from './lib/searchResultsModel.ts';
import { renderText, shaLabel } from './lib/text.ts';
import { useSectionMenu } from './lib/useSectionMenu.ts';
import { ASYNC_FAILURES, type AsyncFailure } from './state/asyncFailures.ts';
import { DetailState } from './state/detail.ts';
import { createDetailActions, type DetailActions } from './state/detailActions.ts';
import { composeAsyncFailureNotice, type FailureNotice } from './state/failureNotice.ts';
import { GraphOrderState } from './state/graphOrder.ts';
import { GraphViewState } from './state/graphView.ts';
import {
  composeLoadMoreAnnouncement,
  composeRefreshAnnouncement,
} from './state/liveAnnouncements.ts';
import { RepoState } from './state/repo.ts';
import { createRepoStates } from './state/repoStates.ts';
import { SearchState } from './state/search.ts';
import { SelectionState } from './state/selection.ts';
import { StashState } from './state/stash.ts';
import {
  type ColumnWidths,
  type DateFormat,
  DEFAULT_COLUMN_WIDTHS,
  DEFAULT_DETAIL_WIDTH,
  type PersistedViewState,
  type ViewStateStore,
} from './state/viewState.ts';
import { WorkingDetailState } from './state/working.ts';
import { type WorktreeCreateSeed, WorktreeState } from './state/worktrees.ts';

const props = defineProps<{
  transport: Transport;
  viewState: ViewStateStore;
  /** Palette command that fired while this webview was cold; `undefined`/`null` means none. */
  pendingUiAction?: { action: UiActionKind; target?: { repoId: string; sha: string } } | null;
  /** App-wide `appearance.dateFormat`; mount value, then live via `MountHandle.update`. Wins over `app.init` and persisted. */
  dateFormat?: DateFormat;
  /** Opens the host's Operations log; absent where the host has none. */
  showOperations?: () => void;
  /** Repo identity for the Studio-style view head; absent hosts get no head. */
  repoHead?: RepoHead;
}>();

const bridge = new BridgeClient(props.transport);
const connectionState = bridge.connectionState;
// Lives as long as the component, like `graphView`; reset in `handleRepoOpened`.
const graphOrder = new GraphOrderState();
const graphView = new GraphViewState(bridge, undefined, graphOrder);
// Hidden kept mount: no background re-walk or relayout until shown.
watch(useGraphVisible(), (visible) => graphView.setSuspended(!visible), { immediate: true });
// One store for the component life; a repo switch resets graphView rather than replacing it.
const selection = new SelectionState(graphView.store);
// Reset via `setRepoId`, not replaced. `actions` is built in `bootstrap()` after `app.init`; template reads sit under `v-if="repoState"`.
const detailState = new DetailState(bridge);
const actions = shallowRef<DetailActions | undefined>(undefined);

// Reset via `setRepoId`, not replaced.
const { refsState, changeRequestState, repoSettingsState, opsState } = createRepoStates(bridge);
const stashState = new StashState(bridge);
// Reset via `setRepoId`, not replaced. Not a graph row, so independent of `SelectionState`.
const workingState = new WorkingDetailState(bridge);
const worktreeState = new WorktreeState(bridge);
const searchState = new SearchState(bridge, refsState, graphView, changeRequestState);

const repoState = shallowRef<RepoState | undefined>(undefined);
// A failed bootstrap renders outside `v-if="repoState"` with a Retry; typical cause is a panel opened before the socket is up.
let booting = false;
const boot = useAsyncAction(async () => {
  booting = true;
  try {
    await bootstrap();
  } finally {
    booting = false;
  }
});
const bootError = boot.error;

const detailOpen = ref(true);
const columnWidths = ref<ColumnWidths>(DEFAULT_COLUMN_WIDTHS);
// Drawn graph column width reported by CommitGrid; differs from the persisted one when lanes need more.
const gridGraphWidth = ref(DEFAULT_COLUMN_WIDTHS.graph);
const dateFormat = ref<DateFormat>(props.dateFormat ?? 'relative');
watch(
  () => props.dateFormat,
  (v) => {
    if (v) dateFormat.value = v;
  },
);
const detailWidth = ref(DEFAULT_DETAIL_WIDTH);
const scrollRow = ref(0);
/** Graph search row open state; toggled by `/`, `Ctrl+F`, `Ctrl+Alt+F`, persisted. */
const searchOpen = ref(false);
/** Collapse-by-default toggle, persisted. Reaches non-reactive `graphOrder` through two explicit call sites, not a watch. */
const collapseBranches = ref(true);
/** One-shot rehydration target for `CommitGrid` `initialScrollRow`; `undefined` until a persisted value is read. */
const initialScrollRow = ref<number | undefined>(undefined);

// `RepoSettingsState`'s own constructor seeds the schema's own default before any repo is open, so
// the `??` fallback below is defence in depth, not the primary path.
const FALLBACK_PAGE_SIZE = SETTINGS['kiraSpace.graph.pageSize'].default;

const pageSize = computed(
  () => repoSettingsState.settings.value['kiraSpace.graph.pageSize'] ?? FALLBACK_PAGE_SIZE,
);

/** `StashDialog.vue`'s create mode default — same "read the schema's own default as the fallback"
 *  shape as `pageSize` above. */
const FALLBACK_INCLUDE_UNTRACKED = SETTINGS['kiraSpace.stash.includeUntracked'].default;
const stashIncludeUntrackedDefault = computed(
  () =>
    repoSettingsState.settings.value['kiraSpace.stash.includeUntracked'] ??
    FALLBACK_INCLUDE_UNTRACKED,
);

/** Fallback for `WorktreeDialog` path pre-fill, same as `stashIncludeUntrackedDefault`. */
const FALLBACK_WORKTREE_BASE_PATH = SETTINGS['kiraSpace.worktree.basePath'].default;
const worktreeBasePathDefault = computed(
  () =>
    repoSettingsState.settings.value['kiraSpace.worktree.basePath'] ?? FALLBACK_WORKTREE_BASE_PATH,
);
const commitGridRef = ref<InstanceType<typeof CommitGrid> | null>(null);
const toolbarRef = ref<InstanceType<typeof AppToolbar> | null>(null);

function triggerRefresh(): void {
  toolbarRef.value?.refresh();
}

async function handleRepoOpened(repoId: string): Promise<void> {
  // A different repo has no sha/scroll to re-resolve.
  pendingSelectionSha.value = null;
  selection.clear();
  // Abort a reveal paging the old repo's history so it cannot select against the reset store.
  revealController?.abort();
  graphView.reset();
  graphOrder.reset();
  clearFailure();
  await graphView.openStream(repoId);
  // An open that succeeded disproves a boot-failure banner (a reconnect or a manual pick). The
  // bootstrap's own opens run while it is pending, where there is nothing to clear.
  if (!booting) boot.reset();
}

// Re-resolve selection by sha once rows reload (boot rehydration and every refresh).
// `selectBySha` clears selection on a miss, so call it only after `CommitStore.rowOfSha` finds the row or the stream is exhausted.
const pendingSelectionSha = ref<string | null>(null);

watch(graphView.generation, () => {
  const sha = selection.sha.value;
  pendingSelectionSha.value = sha;
  // A staged swap can leave `loadedRows` unchanged, which would never re-resolve the selection.
  resolvePendingSelection();
  // A re-walk invalidates rows a menu captured; close both context menus.
  rowMenu.close();
});

const rowMenu = useSectionMenu();

const { text: liveAnnouncement, announce } = useLiveRegion();

/** `main.ts` sets no `app.config.errorHandler`, so unawaited rejections are silent. Fire-and-forget
 *  calls route here into the live region. `transport-closed` is ignored: the view is already gone. */
function reportAsyncError(err: unknown, failure: AsyncFailure, params: MessageParams = {}): void {
  if (err instanceof TransportError && err.code === 'transport-closed') return;
  announce(t(failure.error, { ...params, error: errorText(err) }));
  // A cancel announces but never raises the banner; a graph stream failure already has its own
  // (with Retry) that this generic one would replace.
  if (err instanceof TransportError && err.code === 'cancelled') return;
  if (graphView.streamFailure.value !== undefined) return;
  showFailure(composeAsyncFailureNotice(t(failure.title, params), err), 'async');
}

// Visible banner; latest notice wins.
const failure = shallowRef<FailureNotice | undefined>(undefined);
let failureSource: 'ops' | 'stream' | 'async' | undefined;

function showFailure(notice: FailureNotice, source: 'ops' | 'stream' | 'async'): void {
  failure.value = notice;
  failureSource = source;
}

function clearFailure(source?: 'ops' | 'stream'): void {
  if (source !== undefined && failureSource !== source) return;
  failure.value = undefined;
  failureSource = undefined;
}

watch(opsState.lastFailure, (notice) =>
  notice ? showFailure(notice, 'ops') : clearFailure('ops'),
);
watch(graphView.streamFailure, (notice) =>
  notice ? showFailure(notice, 'stream') : clearFailure('stream'),
);

function retryGraph(): void {
  clearFailure();
  graphView.refresh().catch((err: unknown) => reportAsyncError(err, ASYNC_FAILURES.reloadGraph));
}

function resolvePendingSelection(): void {
  const sha = pendingSelectionSha.value;
  if (sha === null) return;
  const found = graphView.store.rowOfSha(sha) !== -1;
  if (!found && !graphView.exhausted.value) return;
  pendingSelectionSha.value = null;
  // `scrollToRow` is async; nothing to sequence after, so fire-and-forget.
  if (selection.selectBySha(sha)) {
    commitGridRef.value
      ?.scrollToRow(selection.row.value)
      .catch((err: unknown) => reportAsyncError(err, ASYNC_FAILURES.scrollToSelected));
  }
}

watch(graphView.loadedRows, resolvePendingSelection);

/** Checked-out branch first, then stashes, then locals+remotes by `committerDate` desc, then tags.
 *  `buildRowPlan`'s `other` group catches the rest. Tip order picks the group owning a shared
 *  commit, not row order. Rebuilt whole on ref/stash change. */
function buildGraphTips(): TipRef[] {
  const tips: TipRef[] = [];
  const head = refsState.head.value;
  if (head?.kind === 'branch') {
    const branch = refsState.branches.value.find((row) => row.isHead);
    if (branch) {
      tips.push({ sha: branch.objectId, key: `branch:${branch.refname}`, label: branch.shortName });
    }
  } else if (head?.kind === 'detached') {
    tips.push({ sha: head.sha, key: `detached:${head.sha}`, label: shaLabel(head.sha) });
  }
  // `head.kind === 'unborn'` contributes no group 0 tip — no commit exists yet to be one.

  for (const entry of stashState.entries.value) {
    tips.push({ sha: entry.sha, key: `stash:${entry.index}`, label: `stash@{${entry.index}}` });
  }

  // Locals and remotes by `committerDate` desc; ties by kind (branch first), then refname.
  const branchesAndRemotes = [...refsState.branches.value, ...refsState.remoteBranches.value]
    .filter((row) => !row.isHead)
    .sort(
      (a, b) =>
        b.committerDate - a.committerDate ||
        compareNatural(a.kind, b.kind) ||
        compareNatural(a.refname, b.refname),
    );
  for (const row of branchesAndRemotes) {
    tips.push({ sha: row.objectId, key: `ref:${row.refname}`, label: row.shortName });
  }

  const tags = [...refsState.tags.value].sort(
    (a, b) => b.committerDate - a.committerDate || compareNatural(a.refname, b.refname),
  );
  for (const row of tags) {
    tips.push({
      sha: row.peeledObjectId ?? row.objectId,
      key: `tag:${row.refname}`,
      label: row.shortName,
    });
  }

  return tips;
}

watch(
  [
    refsState.branches,
    refsState.remoteBranches,
    refsState.tags,
    refsState.head,
    stashState.entries,
  ],
  () => {
    graphOrder.setTips(buildGraphTips());
    void graphView.rebuildOrder();
  },
);

/** Toolbar collapse toggle: writes through to `graphOrder` and asks for a relayout. `bootstrap()`
 *  applies the persisted value directly, no relayout needed. */
function setCollapseBranches(on: boolean): void {
  collapseBranches.value = on;
  graphOrder.setCollapseEnabled(on);
  void graphView.rebuildOrder();
}
// `GraphOrderState` defaults to false; apply the default before the first rebuild. No relayout, store is empty.
graphOrder.setCollapseEnabled(collapseBranches.value);

// Selection wiring. `DetailState` stays decoupled from `SelectionState`, so this watch joins them.
// `selection.sha` changes only on a real selection change, so a refresh re-resolving the same sha
// never re-fires it and the pane does not flicker.
/** A stash node shows its own changes (`StashState`), not a commit diff: route to
 *  `stashState.select` when the row has a `"stash"` decoration, and clear the other pane. */
function isStashSha(sha: string): boolean {
  const row = graphView.store.rowOfSha(sha);
  if (row === -1) return false;
  return graphView.store.decorationAt(row).some((d) => d.kind === 'stash');
}

watch(
  () => selection.sha.value,
  (sha) => {
    if (sha !== null && isStashSha(sha)) {
      stashState.select(sha);
      detailState.select(null);
    } else {
      detailState.select(sha);
      stashState.select(null);
    }
    // P7 (item 2): selecting any real commit/stash row always clears a working-tree selection —
    // mirrors how selecting a commit already clears `stashState` above.
    workingState.select(false);
    // A stash sha resolves to no PR like any other commit; no special case.
    changeRequestState.select(sha);
  },
);

/** Re-runs the fan-out on reconnect: the same `repoId` reopens so the `watch` never re-fires, yet every state must refetch. */
// First call runs synchronously in setup via `immediate: true`, before the menu/dialog refs below exist (TDZ).
// Everything is already closed then, so this flag skips the clearing block once.
let repoIdStatesAppliedOnce = false;

function applyRepoIdToStates(repoId: string | undefined): void {
  detailState.setRepoId(repoId);
  refsState.setRepoId(repoId);
  opsState.setRepoId(repoId);
  stashState.setRepoId(repoId);
  workingState.setRepoId(repoId);
  worktreeState.setRepoId(repoId);
  searchState.setRepoId(repoId);
  repoSettingsState.setRepoId(repoId);
  changeRequestState.setRepoId(repoId);
  if (repoIdStatesAppliedOnce) {
    // Menus hold a commit/stash from the old repo; close them. A reconnect never bumps `graphView.generation`, so close here too.
    rowMenu.close();
    // Dialog/menu refs name old-repo targets; same stale hazard.
    forceDeleteRefCandidate.value = undefined;
    tagDialogState.value = { open: false, target: '' };
    branchDialogState.value = { open: false, startPoint: '' };
    stashBranchTarget.value = undefined;
    stashCreateOpen.value = false;
    repoSettingsDialogOpen.value = false;
    worktreeCreateRequest.value = undefined;
    renameRefDialogState.value = { open: false, currentName: '' };
  }
  repoIdStatesAppliedOnce = true;
}

watch(() => repoState.value?.activeRepo.value?.repoId, applyRepoIdToStates, { immediate: true });

watch(detailState.announcement, announce, { deep: true });

watch(opsState.announcement, announce, { deep: true });

// Refresh the open working-tree pane's file list on `repo.changed`; no-op via `refresh`'s `selected` guard otherwise.
watch(opsState.statusSummary, () => {
  workingState.refresh();
});

// Forward `revealSha` progress into the live region.
watch(graphView.announcement, announce, { deep: true });

let revealController: AbortController | undefined;

/** Reveal and select a sha that may sit outside the loaded window. Supersedes any reveal in
 *  flight rather than racing it. `"notFound"`/`"cancelled"` select nothing. Shared by
 *  `handleSearchSelect` and the `activeHit` watcher. */
async function revealAndSelectSha(sha: string): Promise<void> {
  revealController?.abort();
  const controller = new AbortController();
  revealController = controller;
  const outcome = await graphView.revealSha(sha, controller.signal);
  if (outcome !== 'found') return;
  const row = graphView.store.rowOfSha(sha);
  if (row === -1) return; // defensive only — revealSha's own contract: "found" means row >= 0
  selection.select(row);
  // `scrollToRow` may expand a collapsed group first; await so the reveal lands.
  await commitGridRef.value?.scrollToRow(row);
}

/** "Open in graph" from the review diff toolbar: opens the repo if not active, then reveals and selects the commit. */
async function revealCommitInGraph(target: { repoId: string; sha: string }): Promise<void> {
  const repo = repoState.value;
  if (!repo) return;
  if (repo.activeRepo.value?.repoId !== target.repoId) {
    const outcome = await repo.open(target.repoId);
    if (outcome.kind !== 'ok') return;
    await handleRepoOpened(outcome.repo.repoId);
  }
  await revealAndSelectSha(target.sha);
}

/** An annotated tag's commit is `peeledObjectId`; other ref kinds use `objectId`. */
async function handleSearchSelect(option: SearchOption): Promise<void> {
  const sha =
    option.kind === 'ref'
      ? (option.hit.ref.peeledObjectId ?? option.hit.ref.objectId)
      : option.hit.sha;
  await revealAndSelectSha(sha);
}

// `next()`/`previous()` only move `activeIndex`; this watcher drives the reveal. `undefined` (not stepped, or empty hits) reveals nothing.
watch(searchState.activeHit, (hit) => {
  if (hit === undefined) return;
  revealAndSelectSha(hit.sha).catch((err: unknown) =>
    reportAsyncError(err, ASYNC_FAILURES.revealSelected),
  );
});

function handleSearchFocusGrid(): void {
  // Escape stage 2 (clear query, focus grid) also closes the row; `focusGrid` fires only from that branch.
  searchOpen.value = false;
  commitGridRef.value?.focusGrid();
}

const searchRowEl = ref<HTMLDivElement | null>(null);
const searchBoxRef = ref<InstanceType<typeof SearchBox> | null>(null);

/** Opens the search row and focuses it next tick, once the input exists in the DOM. */
function openSearch(): void {
  searchOpen.value = true;
  void nextTick().then(() => searchBoxRef.value?.focusInput());
}

/** Closing clears the query (`SearchState.clear()`) — a hidden row holding a live query that
 *  still highlights rows in the grid would be a ghost — and hands focus back to the grid. */
function closeSearch(): void {
  searchOpen.value = false;
  searchState.clear();
  commitGridRef.value?.focusGrid();
}

function toggleSearchRow(): void {
  if (searchOpen.value) closeSearch();
  else openSearch();
}

// Per-commit context menu: `CommitGrid` reports row and position only.
// Capture the commit, not the row: a refresh, switch or reconnect can land while the menu is open. `CommitRecord` is an immutable snapshot.
const tagDialogState = ref<{ open: boolean; target: string }>({ open: false, target: '' });
const branchDialogState = ref<{ open: boolean; startPoint: string }>({
  open: false,
  startPoint: '',
});

function handleGridContextMenu(detail: { row: number; x: number; y: number }): void {
  // Resolve at the real click, when the store is freshest.
  const commit = graphView.store.commitAt(detail.row);
  rowMenu.openAtPoint(
    detail.x,
    detail.y,
    buildRowMenu({
      sha: commit.sha,
      decorations: commit.decoration,
      inProgress: opsState.statusSummary.value?.inProgress ?? null,
    }),
    (id) => onCommitMenuSelect(commit, id),
    { onRestoreFocus: () => commitGridRef.value?.focusGrid() },
  );
}

function handleGridOpenChangeRequest(number: number): void {
  actions.value?.openChangeRequest({ number }).catch((err: unknown) =>
    reportAsyncError(err, ASYNC_FAILURES.openChangeRequest, {
      changeRequestNoun: hostWords(changeRequestState.host.value).changeRequestNoun,
    }),
  );
}

// Uses the commit captured at open, not re-resolved by row.
async function onCommitMenuSelect(commit: CommitRecord, id: string): Promise<void> {
  switch (id) {
    case 'checkoutDetached':
      await opsState.runCheckout(commit.sha, 'detach');
      return;
    case 'createBranchHere':
      branchDialogState.value = { open: true, startPoint: commit.sha };
      return;
    case 'createTagHere':
      tagDialogState.value = { open: true, target: commit.sha };
      return;
    case 'createWorktreeHere':
      // A commit is a point, so use the dialog's detach mode.
      worktreeCreateRequest.value = { mode: 'detach', startPoint: commit.sha };
      return;
    case 'copySha':
      actions.value?.copy(commit.sha, t('git.copy.fullSha.announce'));
      return;
    case 'copyMessage':
      // Subject only, available synchronously; `CommitMeta.vue` copies the full message after detail loads.
      actions.value?.copy(commit.subject, t('git.copy.commitMessage.announce'));
      return;
    default:
      return;
  }
}

// Stash-badge context menu: the grid reports only the row, so resolve the full `StashEntry` from `stashState.entries` by sha.
// Capture the entry at open: a drop/pop before select must not resolve to whatever stash now sits there.
const stashBranchTarget = ref<StashEntry | undefined>(undefined);

function handleStashContextMenu(detail: { row: number; x: number; y: number }): void {
  const commit = graphView.store.commitAt(detail.row);
  const entry = stashState.entries.value.find((e) => e.sha === commit.sha);
  if (!entry) return; // nothing resolvable at the real click target — no menu, as before.
  const captured = entry;
  rowMenu.openAtPoint(
    detail.x,
    detail.y,
    buildStashMenu(
      opsState.statusSummary.value?.inProgress ?? null,
      entry,
      refsState.currentBranchName.value,
    ),
    (id) => onStashMenuSelect(captured, id),
    { onRestoreFocus: () => commitGridRef.value?.focusGrid() },
  );
}

async function onStashMenuSelect(captured: StashEntry, id: string): Promise<void> {
  // Re-check: the stash may have been dropped/popped while the menu was open.
  const entry = stashState.entries.value.find((e) => e.sha === captured.sha);
  if (!entry) return;
  switch (id) {
    case 'stashApply':
      await opsState.runStashApply(entry);
      return;
    case 'stashPop':
      await opsState.runStashPop(entry);
      return;
    case 'stashDrop':
      await opsState.runStashDrop(entry);
      return;
    case 'stashBranch':
      stashBranchTarget.value = entry;
      return;
    case 'stashShow':
      stashState.select(entry.sha);
      return;
    default:
      return;
  }
}

/** `StashList.vue`'s own "Create branch from stash…" row action, bubbled through
 *  `RefsPopover.vue` — same target field the badge context menu's `stashBranch` case sets. */
function handleBranchFromStash(entry: StashEntry): void {
  stashBranchTarget.value = entry;
}

const stashCreateOpen = ref(false);

// App.vue owns the boolean, the dialog owns nothing.
const repoSettingsDialogOpen = ref(false);

// Create-phase seed for `WorktreeDialog`, set by the refs popover, the `createWorktree` palette action and row actions; `undefined` closes it.
const worktreeCreateRequest = ref<WorktreeCreateSeed | undefined>(undefined);

/** Worktree row "Switch": same `repo.open` + `handleRepoOpened` path as `revealCommitInGraph`. */
async function handleSwitchWorktree(path: string): Promise<void> {
  const repo = repoState.value;
  if (!repo) return;
  const outcome = await repo.open(path);
  if (outcome.kind !== 'ok') return;
  await handleRepoOpened(outcome.repo.repoId);
}

/** The create button emits no seed; a ref/commit row action emits one. `{}` keeps dialog defaults. */
function onCreateWorktree(seed?: WorktreeCreateSeed): void {
  worktreeCreateRequest.value = seed ?? {};
}

const viewHeadBindings = computed(() => {
  const repo = repoState.value?.activeRepo.value;
  const head = repo?.head;
  const track = refsState.branches.value.find((b) => b.isHead)?.track;
  const tracked = track !== undefined && track !== 'gone' ? track : undefined;
  const inProgress = opsState.statusSummary.value?.inProgress;
  return {
    headLabel: head === undefined ? undefined : head.kind === 'detached' ? 'detached' : head.name,
    ahead: tracked?.ahead,
    behind: tracked?.behind,
    operation: inProgress ? renderText(describeInProgress(inProgress)) : undefined,
  };
});

// One bindings object for the unborn-HEAD and normal `<AppToolbar>`; read only under `v-else-if="repoState"`.
const toolbarBindings = computed(() => ({
  reportError: reportAsyncError,
  graphView,
  repoState: repoState.value as RepoState,
  refsState,
  opsState,
  stashState,
  worktreeState,
  actions: actions.value,
  changeRequestState,
  searchOpen: searchOpen.value,
  collapseBranches: collapseBranches.value,
  onStashChanges: () => {
    stashCreateOpen.value = true;
  },
  onBranchFromStash: handleBranchFromStash,
  onSwitchWorktree: handleSwitchWorktree,
  onCreateWorktree,
  onOpenRepoSettings: () => {
    repoSettingsDialogOpen.value = true;
  },
  onToggleSearch: toggleSearchRow,
  onToggleCollapseBranches: () => setCollapseBranches(!collapseBranches.value),
}));

// Ref-badge context menu: same `buildRefMenu` table as `RefsPopover`, titled with the branch name.
// A badge has no inline row, so rename opens `RenameRefDialog`.
const renameRefDialogState = ref<{ open: boolean; currentName: string }>({
  open: false,
  currentName: '',
});
const forceDeleteRefCandidate = ref<{ name: string; x: number; y: number } | undefined>(undefined);

function handleGridRefContextMenu(detail: {
  kind: 'branch' | 'remoteBranch';
  name: string;
  x: number;
  y: number;
}): void {
  const isHead =
    detail.kind === 'branch' &&
    refsState.branches.value.some((row) => row.shortName === detail.name && row.isHead);
  rowMenu.openAtPoint(
    detail.x,
    detail.y,
    buildRefMenu({
      kind: detail.kind,
      shortName: detail.name,
      isHead,
      knownRemotes: [],
      inProgress: opsState.statusSummary.value?.inProgress ?? null,
    }),
    (id) => onRefMenuSelect(detail, id),
    { title: detail.name, onRestoreFocus: () => commitGridRef.value?.focusGrid() },
  );
}

async function onRefMenuSelect(
  state: { kind: 'branch' | 'remoteBranch'; name: string; x: number; y: number },
  id: string,
): Promise<void> {
  if (id === 'checkoutRef') {
    const remoteRow =
      state.kind === 'remoteBranch'
        ? refsState.remoteBranches.value.find((row) => row.shortName === state.name)
        : undefined;
    // `remoteRow` should exist; the `?? state.name` fallback is defensive (stale badge before a `refsChanged` refresh).
    const target = remoteRow
      ? remoteCheckoutTarget(remoteRow, refsState.branches.value)
      : state.name;
    await opsState.runCheckout(target, 'switch');
    return;
  }
  if (id === 'renameRef') {
    renameRefDialogState.value = { open: true, currentName: state.name };
    return;
  }
  if (id === 'reviewBranch') {
    await opsState.openReview(state.name);
    return;
  }
  if (id === 'deleteRef') {
    const result = await opsState.branchDelete(state.name, false);
    if (!result.ok && result.error?.kind === 'NotFullyMerged') {
      forceDeleteRefCandidate.value = { name: state.name, x: state.x, y: state.y };
    }
    return;
  }
  if (id === 'createWorktreeHere') {
    // `existingBranch` needs a local branch; a remote-tracking ref may lack one, so create it as new.
    worktreeCreateRequest.value =
      state.kind === 'remoteBranch'
        ? {
            mode: 'newBranch',
            branch: localNameForRemoteBranch(state.name),
            startPoint: state.name,
          }
        : { mode: 'existingBranch', branch: state.name };
  }
}

async function confirmForceDeleteRef(): Promise<void> {
  const candidate = forceDeleteRefCandidate.value;
  forceDeleteRefCandidate.value = undefined;
  if (candidate !== undefined) await opsState.branchDelete(candidate.name, true);
}

// Live region: announce Load-more and Refresh completion. Capture the pre-operation row count
// entering `loadingMore`/`refreshing` so the message reports rows added.
let loadedRowsBeforeLoad = 0;
// Captured when `loading` enters `'refreshing'`, synchronous with `autoRefreshing` being set;
// re-reading at exit may see it reset. Viewport restore and announcement gate both use it.
let refreshWasAuto = false;
let autoRefreshViewportSha: string | undefined;

watch(graphView.loading, (state, previous) => {
  if (state === 'loadingMore' || state === 'refreshing') {
    loadedRowsBeforeLoad = graphView.loadedRows.value;
    if (state === 'refreshing') {
      refreshWasAuto = graphView.autoRefreshing.value;
      const top = refreshWasAuto ? commitGridRef.value?.getViewportTop() : undefined;
      autoRefreshViewportSha = top === undefined ? undefined : graphView.store.shaAt(top);
    }
    return;
  }
  if (state !== 'idle') return;
  if (previous === 'loadingMore') {
    const added = graphView.loadedRows.value - loadedRowsBeforeLoad;
    announce(
      composeLoadMoreAnnouncement(added, graphView.remaining.value, graphView.exhausted.value),
    );
  } else if (previous === 'refreshing') {
    if (refreshWasAuto) {
      // A background refresh neither speaks nor moves the viewport; it wins over the selection's `scrollRowIntoView`.
      if (autoRefreshViewportSha !== undefined) {
        const row = graphView.store.rowOfSha(autoRefreshViewportSha);
        if (row >= 0) commitGridRef.value?.scrollToTopRow(row);
      }
    } else {
      announce(composeRefreshAnnouncement(graphView.loadedRows.value));
    }
  }
});

// `ui.action` dispatcher; only `revealCommit`. Reached via `bridge.on('ui.action')` when live and `props.pendingUiAction` when cold.
function runUiAction(
  action: UiActionKind,
  target?: { readonly repoId: string; readonly sha: string },
): void {
  if (action !== 'revealCommit' || !target) return;
  revealCommitInGraph(target).catch((err: unknown) =>
    reportAsyncError(err, ASYNC_FAILURES.revealCommit),
  );
}

const unsubscribeUiAction = bridge.on('ui.action', (event) =>
  runUiAction(event.action, event.target),
);

onMounted(() => {
  // requestAnimationFrame so the mark lands after the browser has actually painted this
  // frame, not merely after Vue's synchronous mount work.
  requestAnimationFrame(() => {
    performance.mark('kira:first-paint');
    performance.measure('kira:first-paint', undefined, 'kira:first-paint');
  });

  // `kira:layout-complete` is marked by `CommitGrid.handleChunkLayout` on the first applied `LayoutChunk`, not here; marking here would measure ~0ms.
  void startBootstrap();
});

// Cold-bootstrap arm for a palette command fired before the RpcServer was live. Shared by mount and Retry
// so whichever attempt succeeds runs it; runs once because only one bootstrap() resolves.
function onBootstrapSuccess(): void {
  if (props.pendingUiAction) {
    runUiAction(props.pendingUiAction.action, props.pendingUiAction.target);
  }
}

async function startBootstrap(): Promise<void> {
  if (await boot.run()) onBootstrapSuccess();
}

function retryBootstrap(): void {
  void startBootstrap();
}

// The four search toggles/scope round-trip through every write and feed `searchState`.
// Query text is never persisted: a remembered term re-running against a moved repo is stale state.
let lastPersisted: PersistedViewState = {
  version: 8,
  repoId: null,
  loadedRows: 0,
  detailOpen: true,
  scrollRow: 0,
  selectedSha: null,
  columnWidths: DEFAULT_COLUMN_WIDTHS,
  dateFormat: 'relative',
  detailWidth: DEFAULT_DETAIL_WIDTH,
  fileListMode: 'tree',
  searchCaseSensitive: false,
  searchWholeWord: false,
  searchRegex: false,
  searchScope: 'both',
  searchOpen: false,
  collapseBranches: true,
};

// Registered synchronously in setup so it is bound to the component scope and stopped on unmount;
// `bootstrap()` arms it once the persisted state is loaded.
let persistenceArmed = false;
watch(
  [
    () => repoState.value?.activeRepo.value?.repoId ?? null,
    graphView.loadedRows,
    detailOpen,
    scrollRow,
    () => selection.sha.value,
    columnWidths,
    dateFormat,
    detailWidth,
    detailState.listMode,
    searchState.caseSensitive,
    searchState.wholeWord,
    searchState.regex,
    searchState.scope,
    searchOpen,
    collapseBranches,
  ],
  ([
    repoId,
    loadedRows,
    isDetailOpen,
    row,
    selectedSha,
    widths,
    format,
    dWidth,
    listMode,
    searchCaseSensitive,
    searchWholeWord,
    searchRegex,
    searchScope,
    isSearchOpen,
    isCollapseBranches,
  ]) => {
    if (!persistenceArmed) return;
    lastPersisted = {
      ...lastPersisted,
      repoId,
      loadedRows,
      detailOpen: isDetailOpen,
      scrollRow: row,
      selectedSha,
      columnWidths: widths,
      dateFormat: format,
      detailWidth: dWidth,
      fileListMode: listMode,
      searchCaseSensitive,
      searchWholeWord,
      searchRegex,
      searchScope,
      searchOpen: isSearchOpen,
      collapseBranches: isCollapseBranches,
    };
    props.viewState.write(lastPersisted);
  },
);

async function bootstrap(): Promise<void> {
  // A retry re-enters here; dispose the earlier `RepoState` (live `bridge.on` subscription) to avoid a leak.
  repoState.value?.dispose();
  const init = await bridge.init();
  const repo = new RepoState(bridge, init.git);
  repoState.value = repo;
  // `actions` is built exactly once, here, rather than reactively re-derived.
  actions.value = createDetailActions(
    bridge,
    (text) => detailState.announce(text),
    () => repoState.value?.activeRepo.value?.repoId,
  );

  const persisted = props.viewState.read();
  // Kira Space's app-wide date format (mount option, else the server's app.init) wins
  // over what this webview persisted for itself.
  const serverDateFormat = props.dateFormat ?? init.dateFormat;
  if (serverDateFormat) dateFormat.value = serverDateFormat;
  // A failure below must not leave persistence off: the persisted state is loaded, so later user
  // changes still write.
  try {
    let openedFromPersisted = false;
    if (persisted) {
      lastPersisted = persisted;
      detailOpen.value = persisted.detailOpen;
      columnWidths.value = persisted.columnWidths;
      dateFormat.value = serverDateFormat ?? persisted.dateFormat;
      detailWidth.value = persisted.detailWidth;
      initialScrollRow.value = persisted.scrollRow;
      detailState.setListMode(persisted.fileListMode);
      // Search toggles/scope load into `searchState`; query text is never persisted.
      searchState.caseSensitive.value = persisted.searchCaseSensitive;
      searchState.wholeWord.value = persisted.searchWholeWord;
      searchState.regex.value = persisted.searchRegex;
      searchState.scope.value = persisted.searchScope;
      searchOpen.value = persisted.searchOpen;
      // Push to graphOrder directly, not via setCollapseBranches: its relayout would be redone once `openStream` delivers rows.
      collapseBranches.value = persisted.collapseBranches;
      graphOrder.setCollapseEnabled(persisted.collapseBranches);

      // Below `wide`, a persisted `detailOpen: true` must not reopen the pane over a narrow mount.
      // The mount-time `breakpoint` watch ran earlier and this restore lands after `bridge.init()`.
      // A real selection reopens it via the selection watch.
      collapseIfNarrowWithNoSelection();

      if (persisted.repoId) {
        const outcome = await repo.open(persisted.repoId);
        if (outcome.kind === 'ok') {
          openedFromPersisted = true;
          if (persisted.selectedSha) pendingSelectionSha.value = persisted.selectedSha;
          // Fresh `loadedRows` is 0, so the default `resumeThroughRow` replays all host-cached rows in one round trip.
          await graphView.openStream(outcome.repo.repoId);
        }
      }
    }

    // Fall back to the workspace repository (multi-root aware) only if nothing persisted opened;
    // a persisted repo B must win over workspace folder A.
    if (!openedFromPersisted) {
      await repo.refreshList();
      // `NoRepositoryPanel` may let the user pick while this loop awaits; check `repo.activeRepo.value` before each `open()`.
      for (const candidate of repo.candidates.value) {
        if (repo.activeRepo.value) break;
        const outcome = await repo.open(candidate.path);
        if (outcome.kind === 'ok') {
          await handleRepoOpened(outcome.repo.repoId);
          break;
        }
        if (outcome.kind === 'gitUnavailable') break; // git itself is blocked; GitBlockedPanel owns it.
        if (outcome.kind === 'superseded') break; // a newer open (a user's pick) already won.
        // 'notARepository' — a workspace folder that simply is not a repo; try the next one.
      }
    }
  } finally {
    persistenceArmed = true;
  }
}

// Breakpoints use ResizeObserver on the root, not `matchMedia`, which reports window width and is wrong when docked or split.
type Breakpoint = 'wide' | 'narrow' | 'overlay';

function breakpointFor(width: number): Breakpoint {
  if (width >= 900) return 'wide';
  if (width >= 600) return 'narrow';
  return 'overlay';
}

const rootEl = ref<HTMLDivElement | null>(null);
// Per-instance, provided by `main.ts` for a graph tab (kept-mounted siblings); `true` elsewhere. Gates keydown, breakpoint sync and overlay click-outside.
const graphVisible = useGraphVisible();
const overlayDetailRegionEl = ref<HTMLElement | null>(null);
const breakpoint = ref<Breakpoint>('wide');
let breakpointRaf = 0;

/** Collapsed below `wide` with nothing selected; shared by the mount-time restore and the live-resize watch. */
function collapseIfNarrowWithNoSelection(): void {
  if (breakpoint.value !== 'wide' && selection.row.value < 0) detailOpen.value = false;
}

// Entering a narrower breakpoint with nothing selected collapses the pane. Entering with a selection,
// or widening, leaves `detailOpen`: forcing it closed on each widen would fight a deliberate open.
watch(breakpoint, (kind, previous) => {
  if (kind !== 'wide' && previous === 'wide') collapseIfNarrowWithNoSelection();
});

// Below `wide`, selecting a row opens the pane; at `wide` only the grid's toggle/close events do.
watch(
  () => selection.row.value,
  (row) => {
    if (row >= 0 && breakpoint.value !== 'wide') detailOpen.value = true;
  },
);

// Same rule for a stash picked from the picker: it has no row index, so watch the entry.
watch(
  () => stashState.selected.value,
  (entry) => {
    if (entry !== undefined && breakpoint.value !== 'wide') detailOpen.value = true;
  },
);

function toggleDetail(): void {
  detailOpen.value = !detailOpen.value;
}

/** Opens the pane on an unselected row's first click; never toggles, so clicking another row while open keeps it open. */
function openDetail(): void {
  detailOpen.value = true;
}

/** Esc order: open menu, search dropdown, then detail pane/drawer. The first two call `stopPropagation()`
 *  on their `Escape`, so this only sees one both declined. Called by the grid's `closeDetail` and by the
 *  document listener when focus is inside the pane/drawer, outside the grid's keydown reach.
 *  Esc closes the pane in one step. */
const selectionIsStash = computed(() => stashState.selected.value !== undefined);
// P7 (item 2): the strip's own selection wins over a stale row selection — checked first in the
// template's own v-else-if chain, mirroring selectionIsStash's own priority pattern.
const selectionIsWorking = computed(() => workingState.selected.value);

function closeDetail(): void {
  detailOpen.value = false;
}

/** Strip click: force `detailOpen` true and select the working tree. `selection.clear()` fires the
 *  `selection.sha` watch, which clears `detailState`/`stashState`. */
function onSelectWorking(): void {
  selection.clear();
  workingState.select(true);
  detailOpen.value = true;
}

/** Working-tree file open: answered inside the extension, never the Go server, so a direct bridge request rather than a `DetailActions` method. */
async function openWorkingDiff(params: {
  path: string;
  originalPath: string | undefined;
  status: FileChangeKind;
  pinned: boolean;
}): Promise<void> {
  const repoId = repoState.value?.activeRepo.value?.repoId;
  if (!repoId) return;
  await bridge.request('editor.openWorkingDiff', { repoId, ...params });
}

/** True for editable targets the `/` shortcut must not hijack; `Ctrl/Cmd+F` toggles closed. */
function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  // The search row itself is never an editable field to avoid.
  if (searchRowEl.value?.contains(target)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

function onSearchShortcut(event: KeyboardEvent): boolean {
  const isFindCombo = (event.key === 'f' || event.key === 'F') && (event.ctrlKey || event.metaKey);
  if (event.key !== '/' && !isFindCombo) return false;
  if (event.key === '/' && isEditableTarget(event.target)) return false;
  // `Ctrl/Cmd+F` while the row is already open AND focus is inside it closes it — mirroring
  // the usual find-widget second-press-closes gesture. `/` never closes, only opens/focuses.
  if (
    isFindCombo &&
    searchOpen.value &&
    (searchRowEl.value?.contains(document.activeElement) ?? false)
  ) {
    event.preventDefault();
    closeSearch();
    return true;
  }
  event.preventDefault();
  openSearch();
  return true;
}

const contextMenuStore = useContextMenuStore();
// Menu closes on Escape before the bubble listener runs; capture records it was open.
let escapeClosedMenu = false;
useEventListener(
  document,
  'keydown',
  (event: KeyboardEvent) => {
    escapeClosedMenu = event.key === 'Escape' && contextMenuStore.open;
  },
  { capture: true },
);

function onDocumentKeydown(event: KeyboardEvent): void {
  // Several git-ui apps share one document (graph tabs kept mounted, review sidebar). Handle only keys
  // inside this instance's DOM, or, with focus elsewhere, only the instance currently shown.
  const target = event.target;
  const insideThisRoot = !!rootEl.value && target instanceof Node && rootEl.value.contains(target);
  if (!insideThisRoot && !graphVisible.value) return;
  if (onSearchShortcut(event)) return;
  if (event.key === 'Escape' && detailOpen.value && !escapeClosedMenu) closeDetail();
}

// Overlay drawer click-outside: only while showing, at the overlay breakpoint. Uses a template ref, since a document query could match another tab's mount.
onClickOutside(
  overlayDetailRegionEl,
  () => {
    if (!graphVisible.value) return;
    if (breakpoint.value === 'overlay' && detailOpen.value) closeDetail();
  },
  // Menu content teleports to `document.body`, outside the drawer, so picking an item would read as an outside click.
  { ignore: ['[data-reka-popper-content-wrapper]'] },
);

// A hidden kept-mounted host reads 0×0, not a real width (CommitGrid's scheduleResize guard).
function syncBreakpoint(): void {
  if (!graphVisible.value || !rootEl.value) return;
  breakpoint.value = breakpointFor(rootEl.value.clientWidth);
}

function scheduleBreakpointUpdate(): void {
  if (breakpointRaf !== 0) return;
  breakpointRaf = requestAnimationFrame(() => {
    breakpointRaf = 0;
    syncBreakpoint();
  });
}

// Detail pane resize handle (>=900px): same drag-and-clamp as `CommitGrid` columns; not shared because this one persists via `viewState` directly.
const MIN_DETAIL_WIDTH = 240;
const MAX_DETAIL_WIDTH = 640;

function setDetailWidth(next: number): void {
  detailWidth.value = Math.max(MIN_DETAIL_WIDTH, Math.min(MAX_DETAIL_WIDTH, Math.round(next)));
}

// The detail pane is right-docked: `direction="reverse"` widens it as the handle moves left.
const detailWidthPx = computed(() => `${detailWidth.value}px`);

// `exactOptionalPropertyTypes` distinguishes `undefined` from omitted; only spread once `bootstrap()` set one.
const initialScrollRowProp = computed(() =>
  initialScrollRow.value === undefined ? {} : { initialScrollRow: initialScrollRow.value },
);

// The working strip has no row, and a stash is never a graph row, so widen this check beyond `selection.row`.
const hasSelection = computed(
  () => selection.row.value >= 0 || workingState.selected.value || selectionIsStash.value,
);

useEventListener(document, 'keydown', onDocumentKeydown);
useResizeObserver(rootEl, scheduleBreakpointUpdate);
watch(graphVisible, (visible) => {
  if (visible) scheduleBreakpointUpdate();
});

onMounted(syncBreakpoint);

// The server syncs the change request index on its own cadence; a regained focus syncs at once
// and a blur slows it. Debounced so a quick blur/focus pair sends a single request.
const windowFocused = useWindowFocus();
const documentVisibility = useDocumentVisibility();
const appFocused = computed(
  () => windowFocused.value && documentVisibility.value === 'visible' && graphVisible.value,
);
const sendFocus = useDebounceFn(
  (focused: boolean) => changeRequestState.syncFocus(focused),
  TIMING.focusSync,
);
watch(appFocused, (focused) => {
  void sendFocus(focused);
});

onBeforeUnmount(() => {
  if (breakpointRaf !== 0) cancelAnimationFrame(breakpointRaf);
  unsubscribeUiAction();
  graphView.dispose();
  refsState.dispose();
  opsState.dispose();
  stashState.dispose();
  workingState.dispose();
  worktreeState.dispose();
  searchState.dispose();
  repoSettingsState.dispose();
  changeRequestState.dispose();
  repoState.value?.dispose();
  bridge.dispose();
});
</script>

<template>
  <div
    ref="rootEl"
    class="flex flex-col h-full w-full bg-bg text-fg overflow-hidden text-graph-md font-ui"
    :data-connection-state="connectionState"
  >
    <!-- Always present from first paint; e2e wait/assert target in all hosts. -->
    <span class="sr-only" data-testid="connection-state">{{ connectionState }}</span>
    <!-- Polite live region for Load-more/Refresh; unconditional like connection-state. -->
    <div class="sr-only" role="status" aria-live="polite" data-testid="live-announcements">
      {{ liveAnnouncement }}
    </div>
    <!-- Visible half of failures the live region announces. -->
    <FailureBanner
      v-if="failure"
      :notice="failure"
      :show-operations="props.showOperations"
      @dismiss="clearFailure()"
      @retry="retryGraph"
    />
    <!-- Outside the repoState gate: bootError means bootstrap never got that far. -->
    <EmptyState
      v-if="bootError && !repoState"
      fill
      icon="warning"
      data-testid="boot-error"
      :title="t('common.state.loadFailed.title')"
      :description="t('git.app.bootError.error', { error: bootError })"
    >
      <Button variant="toolbar" size="kira" data-testid="boot-retry" @click="retryBootstrap"
        ><CodiconIcon :name="ICON.refresh" :size="13" />
        {{ t('common.action.retry.label') }}
      </Button>
    </EmptyState>
    <template v-else-if="repoState">
      <!-- bootstrap() continues after repoState is set, so its rejections surface here for every sub-branch. -->
      <Alert
        v-if="bootError"
        variant="error"
        strip
        class="shrink-0"
        role="status"
        data-testid="boot-error-banner"
      >
        <AlertDescription>{{
          t('git.app.bootError.error', { error: bootError })
        }}</AlertDescription>
        <AlertAction class="top-1/2 -translate-y-1/2">
          <Button
            variant="dialog"
            size="kira"
            data-testid="boot-error-banner-retry"
            @click="retryBootstrap"
          >
            {{ t('common.action.retry.label') }}
          </Button>
        </AlertAction>
      </Alert>

      <GitBlockedPanel v-if="repoState.git.value.kind !== 'ok'" :status="repoState.git.value" />

      <NoRepositoryPanel
        v-else-if="!repoState.activeRepo.value"
        :repo-state="repoState"
        @repoOpened="handleRepoOpened"
      />

      <template v-else-if="repoState.activeRepo.value.head.kind === 'unborn'">
        <GitViewHead v-if="repoHead" :repo="repoHead" v-bind="viewHeadBindings" />
        <AppToolbar ref="toolbarRef" v-bind="toolbarBindings" />
        <div v-if="searchOpen" ref="searchRowEl" class="flex items-center gap-1 py-1 px-2 shrink-0">
          <SearchBox
            ref="searchBoxRef"
            :search="searchState"
            @select="handleSearchSelect"
            @focus-grid="handleSearchFocusGrid"
            @close="closeSearch"
          />
        </div>
        <EmptyRepositoryPanel :branch-name="repoState.activeRepo.value.head.name" />
      </template>

      <template v-else>
        <GitViewHead v-if="repoHead" :repo="repoHead" v-bind="viewHeadBindings" />
        <AppToolbar ref="toolbarRef" v-bind="toolbarBindings" />
        <div v-if="searchOpen" ref="searchRowEl" class="flex items-center gap-1 py-1 px-2 shrink-0">
          <SearchBox
            ref="searchBoxRef"
            :search="searchState"
            @select="handleSearchSelect"
            @focus-grid="handleSearchFocusGrid"
            @close="closeSearch"
          />
        </div>
        <main class="flex flex-1 min-h-0 min-w-0">
          <section
            class="relative flex-1 min-w-0 flex flex-col bg-bg"
            data-testid="graph-region"
            :aria-label="t('git.graph.region.aria')"
          >
            <UncommittedChangesStrip
              :graph-view="graphView"
              :ops-state="opsState"
              :graph-width="gridGraphWidth"
              @select="onSelectWorking"
            />
            <CommitGrid
              ref="commitGridRef"
              class="flex-1 min-h-0"
              :graph-view="graphView"
              :order="graphOrder"
              :selection="selection"
              :column-widths="columnWidths"
              :date-format="dateFormat"
              :detail-open="detailOpen"
              :search="searchState"
              :change-requests="changeRequestState"
              v-bind="initialScrollRowProp"
              @update:column-widths="columnWidths = $event"
              @graph-width="gridGraphWidth = $event"
              @scroll="scrollRow = $event"
              @toggle-detail="toggleDetail"
              @open-detail="openDetail"
              @closeDetail="closeDetail"
              @refresh="triggerRefresh"
              @context-menu="handleGridContextMenu"
              @ref-context-menu="handleGridRefContextMenu"
              @stash-context-menu="handleStashContextMenu"
              @open-change-request="handleGridOpenChangeRequest"
            />
            <LoadMoreButton
              :graph-view="graphView"
              :page-size="pageSize"
              :report-error="reportAsyncError"
            />
            <span class="sr-only" data-testid="chunk-source">{{
              graphView.lastChunkSource.value ?? ''
            }}</span>
          </section>

          <aside
            v-if="detailOpen && breakpoint !== 'overlay'"
            class="relative shrink-0 bg-bg overflow-auto"
            data-testid="detail-region"
            :aria-label="t('git.detail.region.aria')"
            :style="{ width: detailWidthPx }"
          >
            <ResizeHandle
              v-if="breakpoint === 'wide'"
              class="absolute inset-y-0 left-0 -ml-px z-2"
              :label="t('git.detail.resizeHandle.label')"
              direction="reverse"
              :size="detailWidth"
              :min="MIN_DETAIL_WIDTH"
              :max="MAX_DETAIL_WIDTH"
              @live="setDetailWidth"
              @commit="setDetailWidth"
            />
            <EmptyState
              v-if="!hasSelection"
              fill
              icon="git-commit"
              :title="t('git.detail.noSelection.emptyHint')"
            />
            <WorkingDetailPane
              v-else-if="selectionIsWorking && actions"
              :working-state="workingState"
              :store="graphView.store"
              :actions="actions"
              :open-file="openWorkingDiff"
            />
            <StashDetailPane
              v-else-if="selectionIsStash && actions"
              :stash="stashState"
              :store="graphView.store"
              :actions="actions"
            />
            <DetailPane
              v-else-if="actions"
              :detail-state="detailState"
              :store="graphView.store"
              :actions="actions"
              :change-requests="changeRequestState"
            />
          </aside>
        </main>

        <div
          v-if="detailOpen && breakpoint === 'overlay'"
          class="absolute inset-0 flex justify-end bg-scrim z-(--kira-z-dialog)"
        >
          <aside
            ref="overlayDetailRegionEl"
            class="relative shrink-0 border-l border-border bg-bg overflow-auto w-80 max-w-[90vw] shadow-kira"
            data-testid="detail-region"
            :aria-label="t('git.detail.region.aria')"
          >
            <EmptyState
              v-if="!hasSelection"
              fill
              icon="git-commit"
              :title="t('git.detail.noSelection.emptyHint')"
            />
            <WorkingDetailPane
              v-else-if="selectionIsWorking && actions"
              :working-state="workingState"
              :store="graphView.store"
              :actions="actions"
              :open-file="openWorkingDiff"
            />
            <StashDetailPane
              v-else-if="selectionIsStash && actions"
              :stash="stashState"
              :store="graphView.store"
              :actions="actions"
            />
            <DetailPane
              v-else-if="actions"
              :detail-state="detailState"
              :store="graphView.store"
              :actions="actions"
              :change-requests="changeRequestState"
            />
          </aside>
        </div>

        <!-- Opens auto-focus on Cancel, never the destructive button. -->
        <Popover
          :open="!!forceDeleteRefCandidate"
          @update:open="(v) => !v && (forceDeleteRefCandidate = undefined)"
        >
          <PopoverAnchor as-child>
            <span
              class="fixed size-0"
              aria-hidden="true"
              :style="{
                left: `${forceDeleteRefCandidate?.x ?? 0}px`,
                top: `${forceDeleteRefCandidate?.y ?? 0}px`,
              }"
            />
          </PopoverAnchor>
          <PopoverContent align="start" :side-offset="0" class="w-80" destructive>
            <p>
              {{ t('git.common.forceDelete.body', { name: forceDeleteRefCandidate?.name ?? '' }) }}
            </p>
            <div class="flex justify-end gap-1">
              <Button
                data-dialog-dismiss
                variant="dialog"
                size="kira"
                @click="forceDeleteRefCandidate = undefined"
              >
                {{ t('common.action.cancel.label') }}
              </Button>
              <Button variant="dialog-danger" size="kira" @click="confirmForceDeleteRef">{{
                t('git.common.forceDelete.confirm')
              }}</Button>
            </div>
          </PopoverContent>
        </Popover>
        <RenameRefDialog
          :open="renameRefDialogState.open"
          :current-name="renameRefDialogState.currentName"
          :ops="opsState"
          @close="renameRefDialogState = { open: false, currentName: '' }"
        />
        <BranchDialog
          :open="branchDialogState.open"
          :start-point="branchDialogState.startPoint"
          :ops="opsState"
          @close="branchDialogState = { open: false, startPoint: '' }"
        />
        <TagDialog
          :open="tagDialogState.open"
          :target="tagDialogState.target"
          :existing-tags="refsState.tags.value"
          :ops="opsState"
          @close="tagDialogState = { open: false, target: '' }"
        />
        <CheckoutDialog :ops="opsState" />
        <ForcePushDialog :ops="opsState" />
        <PullDialog :ops="opsState" />
        <PostCheckoutPullDialog :ops="opsState" />
        <StashDialog
          :ops="opsState"
          :create-open="stashCreateOpen"
          :include-untracked-default="stashIncludeUntrackedDefault"
          :branch-target="stashBranchTarget"
          @close="
            stashCreateOpen = false;
            stashBranchTarget = undefined;
          "
        />
        <WorktreeDialog
          :worktrees="worktreeState"
          :ops="opsState"
          :refs="refsState"
          :create-request="worktreeCreateRequest"
          :base-path-default="worktreeBasePathDefault"
          @close="worktreeCreateRequest = undefined"
        />
        <RepoSettingsDialog
          :open="repoSettingsDialogOpen"
          :repo-settings-state="repoSettingsState"
          @close="repoSettingsDialogOpen = false"
        />
      </template>
    </template>
  </div>
</template>
