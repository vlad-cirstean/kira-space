<script setup lang="ts">
/** No `remotes.list` endpoint: remotes come from loaded remote-tracking branches (upstream, else
 * `origin`, else first). Fetch/Pull/Push are absent, not disabled, with no remote. */
import type { StashEntry } from '@kira/git-ipc';
import CodiconIcon from '@theme/CodiconIcon.vue';
import Spinner from '@theme/components/Spinner.vue';
import SplitButton from '@theme/components/SplitButton.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TooltipIconButton from '@theme/components/TooltipIconButton.vue';
import { Button } from '@theme/components/ui/button';
import { DropdownMenuContent } from '@theme/components/ui/dropdown-menu';
import { type MessageKey, t } from '@theme/i18n';
import { ICON } from '@theme/icons';
import MenuItems from '@workbench/components/MenuItems.vue';
import ToolbarSeparator from '@workbench/components/ToolbarSeparator.vue';
import ViewToolbar from '@workbench/components/ViewToolbar.vue';
import { computed, ref } from 'vue';
import { type MenuSection, sectionsToMenuItems } from '../lib/menuModel.ts';
import type { PickerTab } from '../lib/pickerModel.ts';
import { defaultRemoteFor, remoteNamesFrom } from '../lib/rowMenuModel.ts';
import type { AsyncFailure } from '../state/asyncFailures.ts';
import type { ChangeRequestState } from '../state/changeRequests.ts';
import type { DetailActions } from '../state/detailActions.ts';
import type { GraphViewState } from '../state/graphView.ts';
import { composeAutoFetchStoppedAnnouncement } from '../state/liveAnnouncements.ts';
import type { OpsState } from '../state/ops.ts';
import type { RefsState } from '../state/refs.ts';
import type { RepoState } from '../state/repo.ts';
import type { StashState } from '../state/stash.ts';
import type { WorktreeCreateSeed, WorktreeState } from '../state/worktrees.ts';
import PullStrategyPicker from './PullStrategyPicker.vue';
import RefreshButton from './RefreshButton.vue';
// Plain imports: vue-tsc needs the real import to infer the inline handler type; `import type`
// renders an unknown element for a .vue default export.
import RefsPopover from './RefsPopover.vue';

const props = defineProps<{
  graphView: GraphViewState;
  repoState: RepoState;
  refsState: RefsState;
  opsState: OpsState;
  stashState: StashState;
  worktreeState: WorktreeState;
  actions: DetailActions | undefined;
  /** Optional badge source for `RefsPopover.vue`'s branch tips. */
  changeRequestState?: ChangeRequestState;
  /** Drives the toggle's `active` state. */
  searchOpen: boolean;
  collapseBranches: boolean;
  reportError: (err: unknown, failure: AsyncFailure) => void;
}>();
const emit = defineEmits<{
  /** `App.vue` owns the dialog: no pre-flight endpoint, the dialog is the confirm step. */
  (event: 'stashChanges'): void;
  (event: 'branchFromStash', entry: StashEntry): void;
  /** Forwarded from RefsPopover; the toolbar does not act on them (see `WorktreeList.vue`). */
  (event: 'switchWorktree', path: string): void;
  (event: 'createWorktree', seed?: WorktreeCreateSeed): void;
  (event: 'openRepoSettings'): void;
  (event: 'toggleSearch'): void;
  /** The toolbar owns no collapse state: emit, don't own. */
  (event: 'toggleCollapseBranches'): void;
}>();

function openChangeRequest(number: number): void {
  void props.actions?.openChangeRequest({ number });
}

const refreshButtonRef = ref<InstanceType<typeof RefreshButton> | null>(null);
const refsPopoverRef = ref<InstanceType<typeof RefsPopover> | null>(null);
const pullStrategyPickerRef = ref<InstanceType<typeof PullStrategyPicker> | null>(null);

const defaultRemote = computed(() =>
  defaultRemoteFor(
    remoteNamesFrom(props.refsState.remoteBranches.value.map((row) => row.shortName)),
    props.refsState.branches.value.find((row) => row.isHead)?.upstream,
  ),
);
const currentBranch = computed(() => props.refsState.currentBranchName.value);
const hasRemote = computed(() => defaultRemote.value !== undefined);
/** A conflicting merge/rebase blocks Pull/Push but never Fetch. */
const inConflict = computed(() => props.opsState.statusSummary.value?.inProgress !== null);
const remoteBusy = computed(() => props.opsState.activeRemoteOp.value !== undefined);

const fetchDisabled = computed(() => !hasRemote.value || props.opsState.busy.value);
const pushPullDisabled = computed(
  () =>
    !hasRemote.value ||
    currentBranch.value === undefined ||
    props.opsState.busy.value ||
    inConflict.value,
);

const autoFetchStopped = computed(() => props.opsState.autoFetch.value);
const autoFetchTooltip = computed(() => {
  const stopped = autoFetchStopped.value;
  if (stopped === null) return '';
  return composeAutoFetchStoppedAnnouncement(stopped.kind);
});

async function onAutoFetchMarkerClick(): Promise<void> {
  if (hasRemote.value && !fetchDisabled.value) await doFetch();
}

const isForcePushMenuOpen = ref(false);

const pushMenuSections = computed<readonly MenuSection[]>(() => [
  {
    items: [
      {
        id: 'force-push-trigger',
        label: t('git.menu.forcePush.label'),
        disabled: false,
        disabledReason: undefined,
        danger: true,
      },
    ],
  },
]);

const pushMenuItems = computed(() =>
  sectionsToMenuItems(pushMenuSections.value, (id) => {
    if (id === 'force-push-trigger') return doForcePush();
  }),
);

async function doFetch(): Promise<void> {
  const remote = defaultRemote.value;
  if (remote === undefined) return;
  await props.opsState.runFetch(remote);
}

async function doPush(): Promise<void> {
  const remote = defaultRemote.value;
  const branch = currentBranch.value;
  if (remote === undefined || branch === undefined) return;
  await props.opsState.runPush(remote, branch);
}

async function doForcePush(): Promise<void> {
  isForcePushMenuOpen.value = false;
  const remote = defaultRemote.value;
  const branch = currentBranch.value;
  if (remote === undefined || branch === undefined) return;
  await props.opsState.runForcePush(remote, branch);
}

const remoteOpLabel: Record<string, MessageKey> = {
  fetch: 'common.fetching.loading',
  pull: 'git.toolbar.pulling.loading',
  push: 'git.toolbar.pushing.loading',
  forcePush: 'git.toolbar.forcePushing.loading',
  deleteRemoteBranch: 'git.toolbar.deletingRemoteBranch.loading',
};

const progressText = computed(() => {
  const kind = props.opsState.activeRemoteOp.value;
  if (kind === undefined) return '';
  const progress = props.opsState.remoteProgress.value;
  const label = remoteOpLabel[kind];
  if (!progress) return label === undefined ? '' : t(label);
  const phase =
    progress.percent === undefined
      ? progress.phase
      : t('common.progressPercent.label', { label: progress.phase, percent: progress.percent });
  return progress.remote ? t('git.toolbar.progressRemote.status', { phase }) : phase;
});

/** Only fetch and pull's fetch phase are killable; `remote.cancel` answers honestly (`cancelled:
 * false`). */
const cancelDisabledReason = computed(() => {
  switch (props.opsState.activeRemoteOp.value) {
    case 'fetch':
    case 'pull':
      return undefined;
    case 'push':
      return t('git.toolbar.cancelPush.hint');
    case 'forcePush':
      return t('git.toolbar.cancelForcePush.hint');
    case 'deleteRemoteBranch':
      return t('git.toolbar.cancelDeleteRemote.hint');
    default:
      return t('git.toolbar.nothingRunning.hint');
  }
});
const cancellable = computed(() => cancelDisabledReason.value === undefined);

async function doCancel(): Promise<void> {
  await props.opsState.cancelRemote();
}

defineExpose({
  refresh: () => refreshButtonRef.value?.refresh(),
  openBranchPicker: (tab?: PickerTab) => refsPopoverRef.value?.open(tab),
  fetch: doFetch,
  pull: () => pullStrategyPickerRef.value?.run(),
  push: doPush,
  forcePush: doForcePush,
  cancelRemote: doCancel,
});

/** `isClean` rather than a `dirtyPaths` length check: the summary is the object every other
 * toolbar gate reads. */
const stashDisabled = computed(
  () => (props.opsState.statusSummary.value?.isClean ?? true) || props.opsState.busy.value,
);
</script>

<template>
  <!-- axe `aria-allowed-role`: `role="toolbar"` may not override a `<header>`'s implicit banner
       role. -->
  <ViewToolbar role="toolbar" :aria-label="t('git.toolbar.region.aria')">
    <RefsPopover
      ref="refsPopoverRef"
      :refs="refsState"
      :ops="opsState"
      :stash="stashState"
      :worktrees="worktreeState"
      :change-requests="changeRequestState"
      :open-change-request="openChangeRequest"
      @branchFromStash="(entry) => emit('branchFromStash', entry)"
      @switchWorktree="(path) => emit('switchWorktree', path)"
      @createWorktree="(seed) => emit('createWorktree', seed)"
    />
    <ToolbarSeparator />
    <RefreshButton
      ref="refreshButtonRef"
      :graph-view="graphView"
      :repo-state="repoState"
      :report-error="reportError"
    />

    <template v-if="hasRemote">
      <ToolbarSeparator />
      <TextTooltip :text="t('common.fetchTarget.tooltip', { name: defaultRemote ?? '' })">
        <Button
          variant="toolbar"
          size="kira"
          :disabled="fetchDisabled"
          data-testid="fetch-button"
          @click="doFetch"
        >
          <CodiconIcon name="cloud-download" :size="13" />
          {{ t('git.toolbar.fetch.label') }}
        </Button>
      </TextTooltip>

      <PullStrategyPicker
        v-if="currentBranch !== undefined"
        ref="pullStrategyPickerRef"
        :ops="opsState"
        :remote="defaultRemote as string"
        :branch="currentBranch"
        :disabled="pushPullDisabled"
      />

      <SplitButton
        v-model:open="isForcePushMenuOpen"
        :disabled="pushPullDisabled"
        :tooltip="t('git.toolbar.push.tooltip', { remote: defaultRemote ?? '' })"
        :chevron-label="t('git.toolbar.pushOptions.aria')"
        chevron-testid="push-overflow-trigger"
        data-testid="push-button"
        @click="doPush"
      >
        <CodiconIcon name="repo-push" :size="13" />
        {{ t('git.toolbar.push.label') }}
        <template #menu>
          <DropdownMenuContent align="end" :aria-label="t('git.toolbar.pushOptions.aria')">
            <MenuItems :items="pushMenuItems" />
          </DropdownMenuContent>
        </template>
      </SplitButton>
    </template>

    <TextTooltip v-if="autoFetchStopped !== null" :text="autoFetchTooltip"
      ><Button
        variant="toolbar"
        size="kira"
        data-testid="autofetch-stopped"
        @click="onAutoFetchMarkerClick"
      >
        <CodiconIcon name="warning" :size="13" class="text-warn" />
        {{ t('git.toolbar.autoFetchStopped.label') }}
      </Button></TextTooltip
    >

    <ToolbarSeparator />
    <TextTooltip :text="t('git.toolbar.stash.tooltip')">
      <Button
        variant="toolbar"
        size="kira"
        :disabled="stashDisabled"
        data-testid="stash-changes-button"
        @click="emit('stashChanges')"
      >
        <CodiconIcon name="inbox" :size="13" />
        {{ t('git.toolbar.stash.label') }}
      </Button>
    </TextTooltip>

    <span class="flex-1" aria-hidden="true"></span>

    <TooltipIconButton
      icon="list-tree"
      :label="t('git.toolbar.collapseBranches.tooltip')"
      :pressed="collapseBranches"
      data-testid="graph-collapse-toggle"
      @click="emit('toggleCollapseBranches')"
    />

    <TooltipIconButton
      icon="search"
      :label="t('common.action.search.label')"
      :pressed="searchOpen"
      shortcut="view.find"
      data-testid="search-toggle-button"
      @click="emit('toggleSearch')"
    />

    <TooltipIconButton
      :icon="ICON.settings"
      :label="t('git.toolbar.repoSettings.tooltip')"
      data-testid="repo-settings-button"
      @click="emit('openRepoSettings')"
    />

    <div
      v-if="remoteBusy"
      class="inline-flex items-center h-control-sm px-1.5 rounded-kira-sm gap-1 text-muted-foreground text-kira-sm"
      data-testid="remote-progress"
    >
      <Spinner label="" />
      <span class="max-w-65 truncate">{{ progressText }}</span>
      <TooltipIconButton
        :icon="ICON.stop"
        :label="cancellable ? t('common.action.cancel.label') : (cancelDisabledReason ?? '')"
        :disabled="!cancellable"
        disabled-trigger
        data-testid="remote-cancel"
        @click="doCancel"
      />
    </div>
  </ViewToolbar>
</template>
