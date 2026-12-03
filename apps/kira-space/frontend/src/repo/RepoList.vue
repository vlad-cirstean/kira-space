<script setup lang="ts">
import type { WorktreeEntry } from '@kira/git-ipc';
import { PALETTE_COLOR_CHOICES } from '@shared/domain/color';
import type { RepoSummary } from '@shared/domain/repo';
import CodiconIcon from '@theme/CodiconIcon.vue';
import { bandStyle, colourLabel, hueOfName } from '@theme/colour';
import EmptyState from '@theme/components/EmptyState.vue';
import InlineState from '@theme/components/InlineState.vue';
import TextTooltip from '@theme/components/TextTooltip.vue';
import TruncatedText from '@theme/components/TruncatedText.vue';
import { t } from '@theme/i18n';
import { rowIndent, rowVariants } from '@theme/lib/rowVariants';
import { cn } from '@theme/lib/utils';
import { copyAndAnnounce } from '@workbench/behaviour/clipboard';
import { useListNavigation } from '@workbench/behaviour/listNavigation';
import { matchesQuery } from '@workbench/behaviour/match';
import { useSortableReorder } from '@workbench/behaviour/sortableReorder';
import { useTreeShortcuts } from '@workbench/behaviour/treeShortcuts';
import { logError } from '@workbench/bridge/log';
import InlineEditInput from '@workbench/components/InlineEditInput.vue';
import TreeTwisty from '@workbench/components/TreeTwisty.vue';
import TextPromptDialog from '@workbench/prompt/TextPromptDialog.vue';
import { useTextPrompt } from '@workbench/prompt/useTextPrompt';
import { type MenuItem, useContextMenuStore } from '@workbench/state/contextMenu';
import { computed, ref, useTemplateRef, watch } from 'vue';
import { useAdeReposUiStore } from '../ade/v2/state/adeReposUi';
import { useCodeReposStore } from '../state/coderepos';
import { openRepoTerminalTab } from '../state/repoTabs';
import { useTerminalsStore } from '../state/terminals';
import { repoWorkspaceKey, useWorkspaceStore } from '../state/workspace';
import RepoWorktreeRow from './RepoWorktreeRow.vue';
import { useRepoHeadsStore } from './state/repoHeads';
import { useRepoLinksStore } from './state/repoLinks';
import { useRepoVisibilityStore } from './state/repoVisibility';
import { useRepoWorktreeLists } from './state/worktreeQueries';
import { useWorktreesStore, worktreeLabel } from './state/worktrees';

type ColourName = Parameters<typeof colourLabel>[0];

const props = defineProps<{ search: string }>();

const contextMenuStore = useContextMenuStore();
const codeReposStore = useCodeReposStore();
const workspaceStore = useWorkspaceStore();
const repoHeadsStore = useRepoHeadsStore();
const worktreesStore = useWorktreesStore();
const worktreeLists = useRepoWorktreeLists(() => worktreesStore.expandedRows);
const repoLinksStore = useRepoLinksStore();
const visibility = useRepoVisibilityStore();
const terminalsStore = useTerminalsStore();
const reposUi = useAdeReposUiStore();

// Every top-level repo hidden and Show hidden off: empty by choice, not for lack of imports.
const allHidden = computed(() => visibility.listed.length === 0 && visibility.hasHidden);

// A click opens or activates: a highlight-only click is a dead control. An anchor row must read as
// open when any child row is open. Guard on `id`: worktreeRecordId returns '' for a never-opened
// worktree, matching every open repo.
function isOpen(id: string): boolean {
  if (!id) return false;
  return (
    workspaceStore.openRepos.includes(id) ||
    workspaceStore.openRepos.some((o) => repoLinksStore.worktreeParentId(o) === id)
  );
}
function isActive(id: string): boolean {
  return workspaceStore.active === repoWorkspaceKey(id);
}
function onRowClick(id: string): void {
  if (isOpen(id)) workspaceStore.activateWorkspace(repoWorkspaceKey(id));
  else workspaceStore.openRepoWorkspace(id);
}

/** The code_repos id of a once-opened worktree path; '' before. */
function worktreeRecordId(path: string): string {
  return codeReposStore.codeRepoRecordForPath(path)?.id ?? '';
}

// A row with a parentId renders only nested under its anchor (`worktreeEntries`). Reads this
// panel's search box (`props.search`), not the Studio tree's.
const filteredRepos = computed<RepoSummary[]>(() => {
  const topLevel = visibility.listed;
  return topLevel.filter((r) => matchesQuery(r.name, props.search));
});
const hueById = computed(() => new Map(filteredRepos.value.map((r) => [r.id, hueOfName(r.color)])));

// In-app substitute for window.prompt(), which the Electron renderer lacks:
// packages/workbench/src/prompt/useTextPrompt.ts.
const {
  prompt: textPrompt,
  open: promptText,
  submit: submitPrompt,
  cancel: cancelPrompt,
} = useTextPrompt();

// A repo row renames inline; a worktree's record name is not shown in its row, so it keeps the
// prompt.
const renamingRepoId = ref<string | null>(null);

function startRepoRename(id: string): void {
  contextMenuStore.afterClose(() => {
    renamingRepoId.value = id;
  });
}

async function onRenameWorktreeRecord(id: string, currentName: string): Promise<void> {
  const name = await promptText(t('space.repo.panel.rename.title'), currentName);
  if (!name || name.trim() === '') return;
  await codeReposStore.renameCodeRepo(id, name.trim());
}

async function commitRepoRename(id: string, name: string): Promise<void> {
  renamingRepoId.value = null;
  await codeReposStore.renameCodeRepo(id, name);
}

async function onRemoveRepo(id: string, name: string): Promise<void> {
  await codeReposStore.confirmRemoveCodeRepo(id, name);
}

function closeRepo(id: string): void {
  worktreesStore.collapseRepoWorktrees(id);
  workspaceStore.closeRepoWorkspace(id);
}

async function onHideRepo(id: string): Promise<void> {
  await codeReposStore.setCodeRepoHidden(id, true);
  closeRepo(id);
}

// The Rename…/Close/Remove triple both context menus share. Close renders only while `id` isOpen;
// callers gate whether to offer the triple at all.
function recordMenuItems(
  record: { id: string; name: string },
  handlers: { rename: () => void; close: () => void; remove: () => void },
): MenuItem[] {
  const items: MenuItem[] = [
    {
      type: 'item' as const,
      id: 'rename',
      label: t('common.action.rename.label'),
      icon: 'edit',
      shortcut: 'tree.rename',
      run: handlers.rename,
    },
  ];
  if (isOpen(record.id)) {
    items.push({
      type: 'item' as const,
      id: 'close',
      label: t('common.action.close.label'),
      icon: 'close',
      run: handlers.close,
    });
  }
  items.push({
    type: 'item' as const,
    id: 'remove',
    label: t('common.action.remove.label'),
    icon: 'trash',
    danger: true,
    shortcut: 'tree.delete',
    run: handlers.remove,
  });
  return items;
}

function repoIconClass(repo: RepoSummary): string {
  return isOpen(repo.id) ? 'text-fg' : 'text-muted-foreground';
}

function repoMenuItems(repo: RepoSummary): MenuItem[] {
  return [
    {
      type: 'item' as const,
      id: 'open',
      label: t('common.action.open.label'),
      icon: 'folder-opened',
      shortcut: 'tree.open',
      run: () => onRowClick(repo.id),
    },
    {
      type: 'item' as const,
      id: 'copy-path',
      label: t('common.action.copyPath.label'),
      icon: 'copy',
      run: () => void copyAndAnnounce(repo.root, t('common.copy.copiedPath.announce')),
    },
    {
      type: 'item' as const,
      id: 'open-terminal',
      label: t('common.action.openTerminal.label'),
      icon: 'terminal-bash',
      run: () => void openRepoTerminalTab(repo.id, repo.root),
    },
    {
      type: 'item' as const,
      id: 'configure',
      label: t('space.repo.panel.configure.label'),
      icon: 'settings-gear',
      run: () => reposUi.open({ repoId: repo.id }),
    },
    {
      type: 'submenu' as const,
      id: 'color',
      label: t('common.field.colour.label'),
      icon: 'symbol-color',
      items: [
        {
          type: 'radio' as const,
          id: 'color-radio',
          value: repo.color,
          items: PALETTE_COLOR_CHOICES.map((color) => ({
            type: 'option' as const,
            id: `color-${color}`,
            value: color,
            label: colourLabel(color as ColourName),
            swatch: color,
            run: () => codeReposStore.setCodeRepoColor(repo.id, color),
          })),
        },
      ],
    },
    repo.hidden
      ? {
          type: 'item' as const,
          id: 'show',
          label: t('common.action.show.label'),
          icon: 'eye',
          run: () => codeReposStore.setCodeRepoHidden(repo.id, false),
        }
      : {
          type: 'item' as const,
          id: 'hide',
          label: t('common.action.hide.label'),
          icon: 'eye-closed',
          run: () => onHideRepo(repo.id),
        },
    { type: 'separator' as const },
    ...recordMenuItems(repo, {
      rename: () => startRepoRename(repo.id),
      close: () => closeRepo(repo.id),
      remove: () => onRemoveRepo(repo.id, repo.name),
    }),
  ];
}

// Tooltip text: terminalCountAtPath (keyed by canonical cwd) is the whole signal, so terminals
// repaint the row without event plumbing.
function terminalTooltip(n: number): string {
  return t('space.repo.panel.terminalOpen.tooltip', { count: n });
}

// A worktree row's context menu: otherwise no terminal opens at a non-active worktree. "Copy path"
// avoids a one-item menu.
function worktreeMenuItems(repo: RepoSummary, wt: WorktreeEntry): MenuItem[] {
  const items: MenuItem[] = [
    {
      type: 'item' as const,
      id: 'open-terminal',
      label: t('common.action.openTerminal.label'),
      icon: 'terminal-bash',
      run: () => void openRepoTerminalTab(repo.id, wt.path),
    },
    {
      type: 'item' as const,
      id: 'copy-path',
      label: t('common.action.copyPath.label'),
      icon: 'copy',
      run: () => void copyAndAnnounce(wt.path, t('common.copy.copiedPath.announce')),
    },
  ];
  // The flat top-level row is gone, so Rename/Close/Remove live here: same items as
  // onRepoContextMenu, once the worktree has a code_repos row.
  const record = codeReposStore.codeRepoRecordForPath(wt.path);
  if (record) {
    items.push({ type: 'separator' as const });
    items.push(
      ...recordMenuItems(record, {
        rename: () => onRenameWorktreeRecord(record.id, record.name),
        close: () => closeRepo(record.id),
        // Removes the code_repos record, never the worktree on disk: the nested row comes from `git
        // worktree list` and survives.
        remove: () => onRemoveRepo(record.id, record.name),
      }),
    );
  }
  return items;
}

type NavRow =
  | { key: string; kind: 'repo'; repo: RepoSummary }
  | { key: string; kind: 'worktree'; repo: RepoSummary; wt: WorktreeEntry };
const wtKey = (wt: WorktreeEntry): string => `wt:${wt.path}`;
const navRows = computed<NavRow[]>(() =>
  filteredRepos.value.flatMap((repo): NavRow[] => [
    { key: repo.id, kind: 'repo', repo },
    ...(worktreesStore.isWorktreesExpanded(repo.id)
      ? worktreeLists
          .entries(repo.id)
          .map((wt): NavRow => ({ key: wtKey(wt), kind: 'worktree', repo, wt }))
      : []),
  ]),
);
const listEl = useTemplateRef<HTMLElement>('listEl');
const activeNavKey = ref<string | null>(null);
// The roving stop follows the active workspace when it changes elsewhere.
watch(
  () => workspaceStore.active,
  () => {
    const row = navRows.value.find((r) => r.kind === 'repo' && isActive(r.repo.id));
    if (row) activeNavKey.value = row.key;
  },
  { immediate: true },
);

function menuFor(row: NavRow): MenuItem[] {
  return row.kind === 'repo' ? repoMenuItems(row.repo) : worktreeMenuItems(row.repo, row.wt);
}
function activateRow(row: NavRow): void {
  if (row.kind === 'repo') onRowClick(row.repo.id);
  else void worktreesStore.switchToWorktree(row.repo.id, row.wt);
}
function onRowContextMenu(e: MouseEvent, row: NavRow): void {
  // Right-click focuses the row without opening anything.
  activeNavKey.value = row.key;
  contextMenuStore.openContextMenu(e, menuFor(row), {
    onRestoreFocus: () => void nav.focusKey(row.key),
  });
}

// Shared list navigation covers arrows, Home/End, Enter, Space, Shift+F10. No type-ahead: the
// panel's type-to-search owns printable keys.
const nav = useListNavigation<NavRow>({
  container: listEl,
  items: () => navRows.value,
  key: (row) => row.key,
  activeKey: activeNavKey,
  tree: {
    depth: (row) => (row.kind === 'repo' ? 0 : 1),
    isExpanded: (row) => row.kind === 'repo' && worktreesStore.isWorktreesExpanded(row.repo.id),
    hasChildren: (row) => row.kind === 'repo',
    expand: (row) => worktreesStore.toggleRepoWorktrees(row.repo.id),
    collapse: (row) => worktreesStore.toggleRepoWorktrees(row.repo.id),
  },
  onOpen: activateRow,
  onSelect: activateRow,
  onMenu: (row, rect) =>
    contextMenuStore.openContextMenuAt(rect.left, rect.bottom, menuFor(row), {
      onRestoreFocus: () => void nav.focusKey(row.key),
    }),
});

// Drag reorders top-level repos; a search shows a subset, so it pauses.
useSortableReorder(
  listEl,
  () => filteredRepos.value.map((r) => r.id),
  (from, to) =>
    void codeReposStore
      .reorderCodeRepos(from, to)
      .catch((err) => logError('repoList', 'reorder failed', err)),
  {
    draggable: '.repo-entry',
    handle: '[data-testid="repo-row"]',
    disabled: () => props.search.trim() !== '' || filteredRepos.value.length < 2,
  },
);

// F2 renames, Delete removes, Ctrl/Cmd+C copies the focused row's name.
const rowRecord = (row: NavRow): { id: string; name: string } | undefined =>
  row.kind === 'repo' ? row.repo : codeReposStore.codeRepoRecordForPath(row.wt.path);
useTreeShortcuts(nav, {
  'tree.rename': (key) => {
    const row = navRows.value.find((r) => r.key === key);
    if (!row) return;
    if (row.kind === 'repo') startRepoRename(row.repo.id);
    else {
      const record = rowRecord(row);
      if (record) void onRenameWorktreeRecord(record.id, record.name);
    }
  },
  'tree.delete': (key) => {
    const row = navRows.value.find((r) => r.key === key);
    const record = row && rowRecord(row);
    if (record) void onRemoveRepo(record.id, record.name);
  },
  'tree.copyName': (key) => {
    const row = navRows.value.find((r) => r.key === key);
    if (row)
      void copyAndAnnounce(
        row.kind === 'repo' ? row.repo.name : worktreeLabel(row.wt),
        t('common.copy.copied.announce'),
      );
  },
});
</script>

<template>
  <EmptyState
    v-if="allHidden"
    fill
    icon="eye-closed"
    :title="t('space.repo.panel.allHidden.title')"
    :description="t('space.repo.panel.allHidden.description')"
    data-testid="repos-all-hidden"
  />
  <div
    v-else
    ref="listEl"
    class="flex flex-col"
    role="listbox"
    :aria-label="t('common.module.repositories.label')"
  >
    <div v-for="repo in filteredRepos" :key="repo.id" class="repo-entry">
      <!-- biome-ignore lint/a11y/useKeyWithClickEvents: Enter, Space and the arrows come from useListNavigation on the list. -->
      <div
        :class="[
          cn(
            rowVariants({
              layout: 'tree',
              selected: isActive(repo.id),
              muted: repo.hidden,
              banded: !!hueById.get(repo.id),
            }),
            'h-row',
          ),
          { active: isActive(repo.id) },
        ]"
        :style="{ ...rowIndent(0), ...bandStyle(hueById.get(repo.id)) }"
        :data-hue="hueById.get(repo.id) ?? ''"
        data-testid="repo-row"
        :data-repo-id="repo.id"
        role="option"
        :data-nav-key="repo.id"
        :tabindex="nav.tabindexFor(repo.id)"
        :aria-selected="isActive(repo.id)"
        @focus="activeNavKey = repo.id"
        @click="onRowClick(repo.id)"
        @contextmenu.prevent="onRowContextMenu($event, { key: repo.id, kind: 'repo', repo })"
      >
        <!-- AdeFileTreeRow.vue's own twisty, shared via TreeTwisty. -->
        <TreeTwisty
          :expanded="worktreesStore.isWorktreesExpanded(repo.id)"
          :has-children="true"
          :aria-expanded="worktreesStore.isWorktreesExpanded(repo.id)"
          testid="repo-row-expand"
          @toggle="worktreesStore.toggleRepoWorktrees(repo.id)"
        />
        <CodiconIcon
          name="source-control"
          :size="13"
          class="shrink-0"
          :class="repoIconClass(repo)"
        />
        <InlineEditInput
          v-if="renamingRepoId === repo.id"
          :name="repo.name"
          :label="t('common.field.name.label')"
          data-testid="repo-rename-input"
          @commit="(name) => commitRepoRename(repo.id, name)"
          @cancel="renamingRepoId = null"
        />
        <span v-else class="min-w-0 flex-1"
          ><TruncatedText :text="repo.root">{{ repo.name }}</TruncatedText></span
        >
        <!-- A repo row's checked-out branch. The name's `flex-1` makes it yield first; same -->
        <!-- size and colour as `.worktree-badge`. -->
        <TextTooltip v-if="repo.hidden" :text="t('space.common.hidden.status')"
          ><CodiconIcon
            name="eye-closed"
            :size="13"
            class="shrink-0 text-subtle"
            data-testid="repo-hidden-mark"
          /></TextTooltip
        >
        <span
          v-if="repoHeadsStore.repoHeadLabel(repo.id)"
          class="repo-head min-w-0 max-w-5/12 flex-none text-kira-sm text-subtle"
          ><TruncatedText :text="repoHeadsStore.repoHeadLabel(repo.id)" /></span
        >
        <TextTooltip
          v-if="terminalsStore.terminalCountAtPath(repo.root) > 0"
          :text="terminalTooltip(terminalsStore.terminalCountAtPath(repo.root))"
          ><CodiconIcon
            name="terminal-bash"
            :size="12"
            class="shrink-0 text-subtle"
            data-testid="repo-terminal-indicator"
          /></TextTooltip
        >
      </div>
      <section
        v-if="worktreesStore.isWorktreesExpanded(repo.id)"
        class="flex flex-col"
        data-testid="repo-worktrees"
        :aria-label="t('common.module.worktrees.label')"
      >
        <RepoWorktreeRow
          v-for="wt in worktreeLists.entries(repo.id)"
          :key="wt.path"
          :wt="wt"
          :color="repo.color"
          :active="isActive(worktreeRecordId(wt.path))"
          :dimmed="!(wt.isCurrent || isOpen(worktreeRecordId(wt.path)))"
          :nav-key="wtKey(wt)"
          :tabindex="nav.tabindexFor(wtKey(wt))"
          @focus="activeNavKey = wtKey(wt)"
          @click="worktreesStore.switchToWorktree(repo.id, wt)"
          @menu="onRowContextMenu($event, { key: wtKey(wt), kind: 'worktree', repo, wt })"
        />
        <!-- Same indent as the worktree row above. -->
        <InlineState
          v-if="worktreesStore.switchError(repo.id) ?? worktreeLists.error(repo.id)"
          kind="error"
          :style="rowIndent(1)"
          data-testid="repo-worktree-error"
        >
          {{ worktreesStore.switchError(repo.id) ?? worktreeLists.error(repo.id) }}
        </InlineState>
        <InlineState
          v-else-if="worktreeLists.loading(repo.id) && worktreeLists.entries(repo.id).length === 0"
          kind="loading"
          :style="rowIndent(1)"
        >
          {{ t('common.state.loading.loading') }}
        </InlineState>
        <InlineState
          v-else-if="worktreeLists.entries(repo.id).length === 0"
          kind="empty"
          :style="rowIndent(1)"
        >
          {{ t('space.repo.panel.noWorktrees.empty') }}
        </InlineState>
      </section>
    </div>
  </div>

  <TextPromptDialog
    v-if="textPrompt"
    :title="textPrompt.title"
    :model-value="textPrompt.value"
    @update:model-value="(v) => textPrompt && (textPrompt.value = v)"
    @submit="submitPrompt"
    @close="cancelPrompt"
  />
</template>
