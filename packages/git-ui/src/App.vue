<script setup lang="ts">
import CodiconIcon from '@theme/CodiconIcon.vue';
import EmptyState from '@theme/components/EmptyState.vue';
import { Alert, AlertAction, AlertDescription } from '@theme/components/ui/alert';
import { hostWords, type MessageParams, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import { useAsyncAction } from '@workbench/behaviour/asyncAction';
import { errorText } from '@workbench/bridge/codedError';
/** `chunk-source` testid stays on the list region. */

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
// Value import: the template instantiates it; `import type` would render an unknown element.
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
  /** Palette command fired while the webview was cold. */
  pendingUiAction?: { action: UiActionKind; target?: { repoId: string; sha: string } } | null;
  /** App-wide `appearance.dateFormat`; wins over `app.init` and persisted. */
  dateFormat?: DateFormat;
  /** Absent where the host has no Operations log. */
  showOperations?: () => void;
  /** Absent hosts get no Studio-style view head. */
  repoHead?: RepoHead;
}>();

const bridge = new BridgeClient(props.transport);
const connectionState = bridge.connectionState;
const graphOrder = new GraphOrderState();
const graphView = new GraphViewState(bridge, undefined, graphOrder);
// Hidden kept mount: no background re-walk or relayout until shown.
watch(useGraphVisible(), (visible) => graphView.setSuspended(!visible), { immediate: true });
const selection = new SelectionState(graphView.store);
// Reset via `setRepoId`, never replaced; template reads sit under `v-if="repoState"`.
const detailState = new DetailState(bridge);
const actions = shallowRef<DetailActions | undefined>(undefined);

const { refsState, changeRequestState, repoSettingsState, opsState } = createRepoStates(bridge);
const stashState = new StashState(bridge);
// Not a graph row, so independent of `SelectionState`.
const workingState = new WorkingDetailState(bridge);
const worktreeState = new WorktreeState(bridge);
const searchState = new SearchState(bridge, refsState, graphView, changeRequestState);

const repoState = shallowRef<RepoState | undefined>(undefined);
// A failed bootstrap renders a Retry outside `v-if="repoState"`; typical when a panel opens
// before the socket.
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
// Drawn width from CommitGrid; exceeds the persisted one when lanes need more.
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
const searchOpen = ref(false);
/** Persisted; reaches non-reactive `graphOrder` through two explicit call sites, not a watch. */
const collapseBranches = ref(true);
/** One-shot rehydration target for `CommitGrid`; unset until a persisted value is read. */
const initialScrollRow = ref<number | undefined>(undefined);

// `??` is defence in depth: `RepoSettingsState` seeds the default before any repo opens.
const FALLBACK_PAGE_SIZE = SETTINGS['kiraSpace.graph.pageSize'].default;

const pageSize = computed(
  () => repoSettingsState.settings.value['kiraSpace.graph.pageSize'] ?? FALLBACK_PAGE_SIZE,
);

const FALLBACK_INCLUDE_UNTRACKED = SETTINGS['kiraSpace.stash.includeUntracked'].default;
const stashIncludeUntrackedDefault = computed(
  () =>
    repoSettingsState.settings.value['kiraSpace.stash.includeUntracked'] ??
    FALLBACK_INCLUDE_UNTRACKED,
);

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
  // Abort a reveal paging old history, else it selects against the reset store.
  revealController?.abort();
  graphView.reset();
  graphOrder.reset();
  clearFailure();
  await graphView.openStream(repoId);
  // A successful open clears a boot-failure banner; bootstrap's own opens run while `booting`.
  if (!booting) boot.reset();
}

// `selectBySha` clears on a miss: call only once `rowOfSha` finds the row or the stream is
// exhausted.
const pendingSelectionSha = ref<string | null>(null);

watch(graphView.generation, () => {
  const sha = selection.sha.value;
  pendingSelectionSha.value = sha;
  // A staged swap can leave `loadedRows` unchanged, so selection would never re-resolve.
  resolvePendingSelection();
  // A re-walk invalidates rows a menu captured.
  rowMenu.close();
});

const rowMenu = useSectionMenu();

const { text: liveAnnouncement, announce } = useLiveRegion();

/** No `app.config.errorHandler` exists, so fire-and-forget rejections route here;
 * `transport-closed` is ignored. */
function reportAsyncError(err: unknown, failure: AsyncFailure, params: MessageParams = {}): void {
  if (err instanceof TransportError && err.code === 'transport-closed') return;
  announce(t(failure.error, { ...params, error: errorText(err) }));
  // A cancel announces without the banner; a graph stream failure has its own with Retry.
  if (err instanceof TransportError && err.code === 'cancelled') return;
  if (graphView.streamFailure.value !== undefined) return;
  showFailure(composeAsyncFailureNotice(t(failure.title, params), err), 'async');
}

// Latest notice wins.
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
  // Fire-and-forget: nothing follows the async `scrollToRow`.
  if (selection.selectBySha(sha)) {
    commitGridRef.value
      ?.scrollToRow(selection.row.value)
      .catch((err: unknown) => reportAsyncError(err, ASYNC_FAILURES.scrollToSelected));
  }
}

watch(graphView.loadedRows, resolvePendingSelection);

/** Tip order picks the group owning a shared commit; `other` catches the rest. */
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
  // An unborn `head.kind` has no commit to be a group 0 tip.

  for (const entry of stashState.entries.value) {
    tips.push({ sha: entry.sha, key: `stash:${entry.index}`, label: `stash@{${entry.index}}` });
  }

  // Locals and remotes by `committerDate` desc, ties by kind (branch first) then refname.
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

/** Writes `graphOrder` and asks for a relayout; `bootstrap()` applies the persisted value
 * directly. */
function setCollapseBranches(on: boolean): void {
  collapseBranches.value = on;
  graphOrder.setCollapseEnabled(on);
  void graphView.rebuildOrder();
}
// `GraphOrderState` defaults to false; apply before the first rebuild, no relayout (store
// empty).
graphOrder.setCollapseEnabled(collapseBranches.value);

// `DetailState` stays decoupled from `SelectionState`; this watch joins them.
/** A `"stash"` decoration routes to `stashState.select`, not a commit diff. */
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
    // Selecting a commit or stash row clears the working-tree selection.
    workingState.select(false);
    changeRequestState.select(sha);
  },
);

// The first call runs in setup (`immediate`), before menu/dialog refs exist (TDZ): skip clearing
// once.
let repoIdStatesAppliedOnce = false;

// Reconnect reopens the same `repoId`: the watch never re-fires, yet states must refetch.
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
    // Menus hold a commit or stash from the old repo; a reconnect never bumps
    // `graphView.generation`.
    rowMenu.close();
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

// `repo.changed` refreshes the open working-tree file list; `refresh` guards on `selected`.
watch(opsState.statusSummary, () => {
  workingState.refresh();
});

watch(graphView.announcement, announce, { deep: true });

let revealController: AbortController | undefined;

/** Reveal and select a sha outside the loaded window; supersedes a reveal in flight. */
async function revealAndSelectSha(sha: string): Promise<void> {
  revealController?.abort();
  const controller = new AbortController();
  revealController = controller;
  const outcome = await graphView.revealSha(sha, controller.signal);
  if (outcome !== 'found') return;
  const row = graphView.store.rowOfSha(sha);
  if (row === -1) return;
  selection.select(row);
  // `scrollToRow` may expand a collapsed group; await so the reveal lands.
  await commitGridRef.value?.scrollToRow(row);
}

/** Review toolbar's "Open in graph": opens the repo if inactive, then reveals the commit. */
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

// `next()`/`previous()` only move `activeIndex`; this watcher drives the reveal. No hit reveals
// nothing.
watch(searchState.activeHit, (hit) => {
  if (hit === undefined) return;
  revealAndSelectSha(hit.sha).catch((err: unknown) =>
    reportAsyncError(err, ASYNC_FAILURES.revealSelected),
  );
});

function handleSearchFocusGrid(): void {
  // Escape stage 2 (clear query, focus grid) also closes the row.
  searchOpen.value = false;
  commitGridRef.value?.focusGrid();
}

const searchRowEl = ref<HTMLDivElement | null>(null);
const searchBoxRef = ref<InstanceType<typeof SearchBox> | null>(null);

function openSearch(): void {
  searchOpen.value = true;
  void nextTick().then(() => searchBoxRef.value?.focusInput());
}

/** Clears the query: a hidden row holding one would still highlight rows. */
function closeSearch(): void {
  searchOpen.value = false;
  searchState.clear();
  commitGridRef.value?.focusGrid();
}

function toggleSearchRow(): void {
  if (searchOpen.value) closeSearch();
  else openSearch();
}

// Capture the commit, not the row: a refresh, switch or reconnect can land while the menu is
// open.
const tagDialogState = ref<{ open: boolean; target: string }>({ open: false, target: '' });
const branchDialogState = ref<{ open: boolean; startPoint: string }>({
  open: false,
  startPoint: '',
});

function handleGridContextMenu(detail: { row: number; x: number; y: number }): void {
  // Resolve at the click, when the store is freshest.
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
      // A commit is a point: detach mode.
      worktreeCreateRequest.value = { mode: 'detach', startPoint: commit.sha };
      return;
    case 'copySha':
      actions.value?.copy(commit.sha, t('git.copy.fullSha.announce'));
      return;
    case 'copyMessage':
      // Subject only, synchronously; `CommitMeta.vue` copies the full message once detail loads.
      actions.value?.copy(commit.subject, t('git.copy.commitMessage.announce'));
      return;
    default:
      return;
  }
}

// The grid reports only the row; capture the entry at open, since a drop/pop before select would
// resolve to another stash.
const stashBranchTarget = ref<StashEntry | undefined>(undefined);

function handleStashContextMenu(detail: { row: number; x: number; y: number }): void {
  const commit = graphView.store.commitAt(detail.row);
  const entry = stashState.entries.value.find((e) => e.sha === commit.sha);
  if (!entry) return;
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
  // Re-check: the stash may be dropped or popped while the menu is open.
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

function handleBranchFromStash(entry: StashEntry): void {
  stashBranchTarget.value = entry;
}

const stashCreateOpen = ref(false);

const repoSettingsDialogOpen = ref(false);

// Create-phase seed for `WorktreeDialog`; `undefined` closes it.
const worktreeCreateRequest = ref<WorktreeCreateSeed | undefined>(undefined);

/** Same `repo.open` and `handleRepoOpened` path as `revealCommitInGraph`. */
async function handleSwitchWorktree(path: string): Promise<void> {
  const repo = repoState.value;
  if (!repo) return;
  const outcome = await repo.open(path);
  if (outcome.kind !== 'ok') return;
  await handleRepoOpened(outcome.repo.repoId);
}

/** The create button emits no seed, a row action emits one; `{}` keeps dialog defaults. */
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

// One bindings object for the unborn-HEAD and normal toolbar; read only under
// `v-else-if="repoState"`.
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

// Same `buildRefMenu` table as `RefsPopover`; no inline row, so rename opens `RenameRefDialog`.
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
    // `remoteRow` should exist; the fallback covers a stale badge before a `refsChanged`
    // refresh.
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
    // `existingBranch` needs a local branch; a remote-tracking ref may lack one, so create it as
    // new.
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

// Row count captured on entering `loadingMore` or `refreshing`, to announce rows added.
let loadedRowsBeforeLoad = 0;
// Captured on entering `'refreshing'`, with `autoRefreshing`; re-reading at exit may see it
// reset.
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
      // A background refresh neither speaks nor moves the viewport, overriding
      // `scrollRowIntoView`.
      if (autoRefreshViewportSha !== undefined) {
        const row = graphView.store.rowOfSha(autoRefreshViewportSha);
        if (row >= 0) commitGridRef.value?.scrollToTopRow(row);
      }
    } else {
      announce(composeRefreshAnnouncement(graphView.loadedRows.value));
    }
  }
});

// `ui.action` dispatcher, only `revealCommit`; `bridge.on('ui.action')` when live,
// `props.pendingUiAction` when cold.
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
  // Mark after the browser paints this frame, not after Vue's sync mount work.
  requestAnimationFrame(() => {
    performance.mark('kira:first-paint');
    performance.measure('kira:first-paint', undefined, 'kira:first-paint');
  });

  // `CommitGrid.handleChunkLayout` marks `kira:layout-complete`; marking here would measure
  // about 0 ms.
  void startBootstrap();
});

// Cold-bootstrap arm for a palette command fired before the RpcServer was live; runs once.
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

// Search toggles round-trip every write; query text is never persisted (a stale term would
// re-run on a moved repo).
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

// Registered in setup, so it binds to the component scope and stops on unmount; `bootstrap()`
// arms it.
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
  // A retry re-enters: dispose the earlier `RepoState` to avoid leaking its `bridge.on`
  // subscription.
  repoState.value?.dispose();
  const init = await bridge.init();
  const repo = new RepoState(bridge, init.git);
  repoState.value = repo;
  // Built once here, not reactively re-derived.
  actions.value = createDetailActions(
    bridge,
    (text) => detailState.announce(text),
    () => repoState.value?.activeRepo.value?.repoId,
  );

  const persisted = props.viewState.read();
  // App-wide date format (mount option, else server's `app.init`) wins over the persisted one.
  const serverDateFormat = props.dateFormat ?? init.dateFormat;
  if (serverDateFormat) dateFormat.value = serverDateFormat;
  // A failure below must not leave persistence off: persisted state is loaded.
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
      searchState.caseSensitive.value = persisted.searchCaseSensitive;
      searchState.wholeWord.value = persisted.searchWholeWord;
      searchState.regex.value = persisted.searchRegex;
      searchState.scope.value = persisted.searchScope;
      searchOpen.value = persisted.searchOpen;
      // Set `graphOrder` directly: `setCollapseBranches` would relayout again once `openStream`
      // delivers rows.
      collapseBranches.value = persisted.collapseBranches;
      graphOrder.setCollapseEnabled(persisted.collapseBranches);

      // Below `wide` a persisted `detailOpen: true` must not reopen the pane: the breakpoint
      // watch ran earlier.
      collapseIfNarrowWithNoSelection();

      if (persisted.repoId) {
        const outcome = await repo.open(persisted.repoId);
        if (outcome.kind === 'ok') {
          openedFromPersisted = true;
          if (persisted.selectedSha) pendingSelectionSha.value = persisted.selectedSha;
          // Fresh `loadedRows` is 0, so `resumeThroughRow` replays all host-cached rows in one
          // round trip.
          await graphView.openStream(outcome.repo.repoId);
        }
      }
    }

    // Fall back to the workspace repository (multi-root aware) only if nothing persisted opened.
    if (!openedFromPersisted) {
      await repo.refreshList();
      // The user may pick while this loop awaits: check `repo.activeRepo.value` before each
      // `open()`.
      for (const candidate of repo.candidates.value) {
        if (repo.activeRepo.value) break;
        const outcome = await repo.open(candidate.path);
        if (outcome.kind === 'ok') {
          await handleRepoOpened(outcome.repo.repoId);
          break;
        }
        if (outcome.kind === 'gitUnavailable') break; // `GitBlockedPanel` owns it.
        if (outcome.kind === 'superseded') break; // a newer open won.
        // 'notARepository': try the next folder.
      }
    }
  } finally {
    persistenceArmed = true;
  }
}

// `ResizeObserver` on the root, not `matchMedia`, which reports window width (wrong when docked
// or split).
type Breakpoint = 'wide' | 'narrow' | 'overlay';

function breakpointFor(width: number): Breakpoint {
  if (width >= 900) return 'wide';
  if (width >= 600) return 'narrow';
  return 'overlay';
}

const rootEl = ref<HTMLDivElement | null>(null);
// Provided by `main.ts` per graph tab (kept-mounted siblings), `true` elsewhere; gates keydown,
// breakpoint sync, overlay click-outside.
const graphVisible = useGraphVisible();
const overlayDetailRegionEl = ref<HTMLElement | null>(null);
const breakpoint = ref<Breakpoint>('wide');
let breakpointRaf = 0;

/** Below `wide` with nothing selected; shared by mount-time restore and live-resize watch. */
function collapseIfNarrowWithNoSelection(): void {
  if (breakpoint.value !== 'wide' && selection.row.value < 0) detailOpen.value = false;
}

// Narrowing with nothing selected collapses; widening leaves `detailOpen`, or it would fight a
// deliberate open.
watch(breakpoint, (kind, previous) => {
  if (kind !== 'wide' && previous === 'wide') collapseIfNarrowWithNoSelection();
});

// Below `wide`, selecting a row opens the pane.
watch(
  () => selection.row.value,
  (row) => {
    if (row >= 0 && breakpoint.value !== 'wide') detailOpen.value = true;
  },
);

// Same for a stash from the picker: no row index, so watch the entry.
watch(
  () => stashState.selected.value,
  (entry) => {
    if (entry !== undefined && breakpoint.value !== 'wide') detailOpen.value = true;
  },
);

function toggleDetail(): void {
  detailOpen.value = !detailOpen.value;
}

/** Opens on an unselected row's first click, never toggles: another row click keeps it open. */
function openDetail(): void {
  detailOpen.value = true;
}

/** Esc order: open menu, search dropdown, detail pane; the first two `stopPropagation()`. */
const selectionIsStash = computed(() => stashState.selected.value !== undefined);
// The strip's selection wins over a stale row selection: checked first in the template.
const selectionIsWorking = computed(() => workingState.selected.value);

function closeDetail(): void {
  detailOpen.value = false;
}

/** `selection.clear()` fires the `selection.sha` watch, which clears `detailState` and
 * `stashState`. */
function onSelectWorking(): void {
  selection.clear();
  workingState.select(true);
  detailOpen.value = true;
}

/** Answered inside the extension, never the Go server, so a direct bridge request, not a
 * `DetailActions` method. */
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

/** Editable targets the `/` shortcut must not hijack; `Ctrl/Cmd+F` toggles closed. */
function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (searchRowEl.value?.contains(target)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || target.isContentEditable;
}

function onSearchShortcut(event: KeyboardEvent): boolean {
  const isFindCombo = (event.key === 'f' || event.key === 'F') && (event.ctrlKey || event.metaKey);
  if (event.key !== '/' && !isFindCombo) return false;
  if (event.key === '/' && isEditableTarget(event.target)) return false;
  // `Ctrl/Cmd+F` closes the row when focus is inside it; `/` only opens or focuses.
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
// The menu closes on Escape before the bubble listener runs; capture records it was open.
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
  // Several git-ui apps share one document: handle keys inside this DOM, else only the shown
  // instance.
  const target = event.target;
  const insideThisRoot = !!rootEl.value && target instanceof Node && rootEl.value.contains(target);
  if (!insideThisRoot && !graphVisible.value) return;
  if (onSearchShortcut(event)) return;
  if (event.key === 'Escape' && detailOpen.value && !escapeClosedMenu) closeDetail();
}

// Template ref, not a document query, which could match another tab's mount.
onClickOutside(
  overlayDetailRegionEl,
  () => {
    if (!graphVisible.value) return;
    if (breakpoint.value === 'overlay' && detailOpen.value) closeDetail();
  },
  // Menu content teleports to `document.body`, so picking an item would read as outside.
  { ignore: ['[data-reka-popper-content-wrapper]'] },
);

// A hidden kept-mounted host reads 0×0, not a real width (`scheduleResize` guard).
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

// Same drag-and-clamp as `CommitGrid` columns; not shared, since this one persists via
// `viewState`.
const MIN_DETAIL_WIDTH = 240;
const MAX_DETAIL_WIDTH = 640;

function setDetailWidth(next: number): void {
  detailWidth.value = Math.max(MIN_DETAIL_WIDTH, Math.min(MAX_DETAIL_WIDTH, Math.round(next)));
}

// Right-docked: `direction="reverse"` widens as the handle moves left.
const detailWidthPx = computed(() => `${detailWidth.value}px`);

// `exactOptionalPropertyTypes` separates `undefined` from omitted; spread only once
// `bootstrap()` set one.
const initialScrollRowProp = computed(() =>
  initialScrollRow.value === undefined ? {} : { initialScrollRow: initialScrollRow.value },
);

// The working strip has no row and a stash is never a graph row, so check beyond
// `selection.row`.
const hasSelection = computed(
  () => selection.row.value >= 0 || workingState.selected.value || selectionIsStash.value,
);

useEventListener(document, 'keydown', onDocumentKeydown);
useResizeObserver(rootEl, scheduleBreakpointUpdate);
watch(graphVisible, (visible) => {
  if (visible) scheduleBreakpointUpdate();
});

onMounted(syncBreakpoint);

// Regained focus syncs change requests at once, a blur slows the server cadence; debounced so a
// blur/focus pair sends one request.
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
    <!-- Present from first paint: wait/assert target in all hosts. -->
    <span class="sr-only" data-testid="connection-state">{{ connectionState }}</span>
    <!-- Polite live region for Load-more and Refresh. -->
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
      <!-- `bootstrap()` continues after `repoState` is set, so its rejections surface here. -->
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
