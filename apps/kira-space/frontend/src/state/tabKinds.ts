import { shortSha } from '@kira/git-core';
import type { PaletteColor } from '@shared/domain/color';
import { t } from '@theme/i18n';
import { scriptRunState } from '@workbench/automations/runs/runStates';
import type { MenuItem } from '@workbench/state/contextMenu';
import { scriptRunTabKind } from '@workbench/tabs/scriptRunTabKind';
import { terminalTabKind } from '@workbench/tabs/terminalTabKind';
import { parseStateWith, type TabKindRegistry } from '@workbench/tabs/types';
import { useRepoLinksStore } from '../repo/state/repoLinks';
import { STUDIO_TAB_KINDS } from '../studio/state/tabKinds';
import {
  dropLocalFileTab,
  dropRepoDiffTab,
  dropRepoFileTab,
  dropRepoMultiDiffTab,
} from '../views/repo/editors';
import { useCodeReposStore } from './coderepos';
import { useFileEditStore } from './fileEdit';
import {
  asRepoFileTab,
  defaultLocalFileTabState,
  defaultRepoDiffTabState,
  defaultRepoFileTabState,
  defaultRepoGraphTabState,
  defaultRepoMultiDiffTabState,
  type LocalFileTabRecord,
  type LocalFileTabState,
  localFileTabStateSchema,
  type RepoDiffTabRecord,
  type RepoDiffTabState,
  type RepoFileTabRecord,
  type RepoFileTabState,
  type RepoGraphTabRecord,
  type RepoGraphTabState,
  type RepoMultiDiffTabRecord,
  type RepoMultiDiffTabState,
  repoDiffTabStateSchema,
  repoFileTabStateSchema,
  repoGraphTabStateSchema,
  repoMultiDiffTabStateSchema,
  SPACE_TAB_KIND_MODE,
  type SpaceTabKind,
  type TabKind,
  type TabRecord,
} from './tabDomain';
import { useTerminalsStore } from './terminals';

// kira-space's tab-kind registry, split from workbench/tabViews.ts like Studio's state/tabKinds.ts, trimmed to this app's five kinds (repo-graph/repo-file/repo-diff/repo-multi-diff/terminal). Entries match Studio's except the workspace-key lookups: TabRecord.workspaceId is the bare repoId (no `repo:` prefix), and railColor uses PaletteColor directly.
// `SpaceTabKind` lives in state/tabDomain.ts; `TabKindDef` is `@workbench/tabs/types`'s generic contract, instantiated via `TabKindRegistry`.

/** A codicon name, or a file path whose icon comes from the shared seti set
 *  (`repo/fileIcon.ts`) — the same rule the repo file tree and the diff tree already use. */
type TabIcon = string | { readonly filePath: string };

function noDrop(): void {
  // repo-graph has no page store of its own — nothing to free.
}

// A repo-file tab's `path` is a plain repository-relative path, not an encoded NodePath, so it gets a basename-only title rather than pathTail's "kind:name" parsing.
// Also used for repo-diff titles (repoDiffTitle below); asRepoFileTab returns null there, so the revision suffix appears only on a repo-file tab pinned to a revision.
function repoFileTitle(tab: TabRecord): string {
  const idx = tab.path.lastIndexOf('/');
  const base = idx < 0 ? tab.path : tab.path.slice(idx + 1);
  const rev = asRepoFileTab(tab)?.state.rev;
  return rev == null ? base : `${base} (${shortSha(rev)})`;
}

// Basename-only like repoFileTitle, plus a suffix telling a diff tab from a file tab on the same path. A commit diff (revision pair present) is titled with both short shas, so two commits' diffs of one file read as different tabs.
function repoDiffTitle(tab: TabRecord): string {
  const diff = tab as RepoDiffTabRecord;
  if (diff.state.left !== null && diff.state.right !== null) {
    const left = diff.state.leftLabel ?? shortSha(diff.state.left);
    const right = diff.state.rightLabel ?? shortSha(diff.state.right);
    return `${repoFileTitle(tab)} (${left} ↔ ${right})`;
  }
  return `${repoFileTitle(tab)} (Working Tree)`;
}

// No `repoFileTitle`-style basename — `path` doesn't exist on this kind (it covers a whole
// commit's file set, not one file), so the title is the revision pair plus a file count.
function repoMultiDiffTitle(tab: TabRecord): string {
  const diff = tab as RepoMultiDiffTabRecord;
  const count = diff.state.files.length;
  return `${diff.state.leftLabel} ↔ ${diff.state.rightLabel} (${count} file${count === 1 ? '' : 's'})`;
}

// A repo tab's rail carries its repository's chosen colour; 'none' keeps the reserved slot empty.
function repoRailColor(tab: TabRecord): PaletteColor | undefined {
  const color = useRepoLinksStore().repoColorOf(tab.workspaceId);
  return color === 'none' ? undefined : color;
}

const SPACE_TAB_KINDS: TabKindRegistry<SpaceTabKind, TabRecord, TabIcon, PaletteColor, MenuItem> = {
  'repo-graph': {
    mode: SPACE_TAB_KIND_MODE['repo-graph'],
    title: (tab) =>
      useCodeReposStore().codeRepoRecord(tab.workspaceId ?? '')?.name ?? t('common.graph.label'),
    icon: () => 'source-control',
    railColor: repoRailColor,
    defaultState: (): RepoGraphTabState => defaultRepoGraphTabState(),
    // Never actually reached (`pinned: true` refuses duplication, state/tabs.ts), but a real
    // default rather than `{}` keeps this consistent with every other kind's own duplicateState.
    duplicateState: (_tab: RepoGraphTabRecord): RepoGraphTabState => defaultRepoGraphTabState(),
    dropResources: noDrop,
    menuExtras: () => [],
    parseState: parseStateWith(repoGraphTabStateSchema),
    pinned: true,
    keepMounted: true,
  },
  // One opened repository file, rendered by Monaco (read-only). The same seti icon the task Files
  // tree shows for this path (AdeFileTreeRow.vue's fileIconStyle, repo/fileIcon.ts).
  'repo-file': {
    mode: SPACE_TAB_KIND_MODE['repo-file'],
    title: repoFileTitle,
    icon: (tab) => ({ filePath: tab.path }),
    railColor: repoRailColor,
    defaultState: (): RepoFileTabState => defaultRepoFileTabState(),
    duplicateState: (tab: RepoFileTabRecord): RepoFileTabState => ({ ...tab.state }),
    // Disposes the live editor widget (if any) and the cached model — RepoFileView.vue's own
    // unmount (a mere tab switch) never reaches this; only an actual close does.
    dropResources: (tabId) => dropRepoFileTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoFileTabStateSchema),
    // An edit buffer with unsaved changes: closing the tab asks to discard first.
    isDirty: (tabId) => useFileEditStore().isDirty(tabId),
    badge: (tab) =>
      useFileEditStore().isDirty(tab.id)
        ? { icon: 'circle-filled', tooltip: t('common.state.unsavedChanges.status') }
        : null,
  },
  // An externally opened file outside every imported repository (`path` is absolute): the title
  // is the basename. No rail colour: no repository behind it.
  'local-file': {
    mode: SPACE_TAB_KIND_MODE['local-file'],
    title: repoFileTitle,
    icon: (tab) => ({ filePath: tab.path }),
    railColor: () => undefined,
    defaultState: (): LocalFileTabState => defaultLocalFileTabState(),
    duplicateState: (tab: LocalFileTabRecord): LocalFileTabState => ({ ...tab.state }),
    dropResources: (tabId) => dropLocalFileTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(localFileTabStateSchema),
  },
  // A HEAD-vs-worktree diff, opened from "Open changes": read-only, same shape as 'repo-file'; no badge, no pinned.
  'repo-diff': {
    mode: SPACE_TAB_KIND_MODE['repo-diff'],
    title: repoDiffTitle,
    icon: () => 'git-compare',
    railColor: repoRailColor,
    defaultState: (): RepoDiffTabState => defaultRepoDiffTabState(),
    // A commit diff's revision pair must survive duplication — resetting to `{}` would silently
    // turn a duplicated commit-diff tab into a HEAD-vs-worktree one.
    duplicateState: (tab: RepoDiffTabRecord): RepoDiffTabState => ({ ...tab.state }),
    dropResources: (tabId) => dropRepoDiffTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoDiffTabStateSchema),
  },
  // One commit's whole changed-file set, one tab: read-only, same shape as 'repo-diff'; no badge, no pinned.
  'repo-multi-diff': {
    mode: SPACE_TAB_KIND_MODE['repo-multi-diff'],
    title: repoMultiDiffTitle,
    icon: () => 'diff-multiple',
    railColor: repoRailColor,
    // Never reached through a generic "new tab of this kind" affordance (openRepoMultiDiffTab supplies a real files/revision pair); this placeholder only satisfies TabKindDef's required member.
    defaultState: (): RepoMultiDiffTabState =>
      defaultRepoMultiDiffTabState([], { left: '', right: '', leftLabel: '', rightLabel: '' }),
    // files/review are copied fresh so editing the duplicate's state cannot reach back into the original's.
    duplicateState: (tab: RepoMultiDiffTabRecord): RepoMultiDiffTabState => ({
      ...tab.state,
      files: [...tab.state.files],
      review: tab.state.review ? { ...tab.state.review } : null,
    }),
    dropResources: (tabId) => dropRepoMultiDiffTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoMultiDiffTabStateSchema),
  },
  // An embedded shell at one worktree's directory, rendered with @xterm/xterm. A launch's label (script name, 'Claude Code') wins over the cwd basename. The descriptor is workbench's shared terminalTabKind.
  terminal: terminalTabKind<'terminal', TabRecord, TabIcon, PaletteColor, MenuItem>(
    SPACE_TAB_KIND_MODE.terminal,
    (tabId) => useTerminalsStore().closeTerminalSession(tabId),
    (tabId) => useTerminalsStore().terminalSession(tabId),
  ),
  'script-run': scriptRunTabKind<'script-run', TabRecord, TabIcon, PaletteColor, MenuItem>(
    SPACE_TAB_KIND_MODE['script-run'],
    scriptRunState,
  ),
};

export const TAB_KINDS: TabKindRegistry<TabKind, TabRecord, TabIcon, PaletteColor, MenuItem> = {
  ...SPACE_TAB_KINDS,
  ...STUDIO_TAB_KINDS,
};
