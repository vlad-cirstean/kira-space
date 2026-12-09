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

// Tab-kind registry for this app's five kinds, split from workbench/tabViews.ts.
// `TabRecord.workspaceId` is the bare repoId; railColor uses PaletteColor.

/** Codicon name, or a file path whose icon comes from the shared seti set (`repo/fileIcon.ts`). */
type TabIcon = string | { readonly filePath: string };

function noDrop(): void {
  // repo-graph has no page store to free.
}

// A repo-file `path` is repo-relative, not an encoded NodePath: basename-only title, also used by
// repo-diff titles.
function repoFileTitle(tab: TabRecord): string {
  const idx = tab.path.lastIndexOf('/');
  const base = idx < 0 ? tab.path : tab.path.slice(idx + 1);
  const rev = asRepoFileTab(tab)?.state.rev;
  return rev == null ? base : `${base} (${shortSha(rev)})`;
}

// Basename plus a suffix telling a diff tab from a file tab; a commit diff shows both short shas.
function repoDiffTitle(tab: TabRecord): string {
  const diff = tab as RepoDiffTabRecord;
  if (diff.state.left !== null && diff.state.right !== null) {
    const left = diff.state.leftLabel ?? shortSha(diff.state.left);
    const right = diff.state.rightLabel ?? shortSha(diff.state.right);
    return `${repoFileTitle(tab)} (${left} ↔ ${right})`;
  }
  return `${repoFileTitle(tab)} (Working Tree)`;
}

// No `path` here (a whole commit's file set): title is the revision pair plus a file count.
function repoMultiDiffTitle(tab: TabRecord): string {
  const diff = tab as RepoMultiDiffTabRecord;
  const count = diff.state.files.length;
  return `${diff.state.leftLabel} ↔ ${diff.state.rightLabel} (${count} file${count === 1 ? '' : 's'})`;
}

// Rail carries the repository's chosen colour; 'none' keeps the slot empty.
function repoRailColor(tab: TabRecord): PaletteColor | undefined {
  const color = useRepoLinksStore().repoColorOf(tab.workspaceId);
  return color === 'none' ? undefined : color;
}

// Unsaved edit buffer of a file tab: closing asks to discard first, and the tab shows a dot.
const dirtyMarks = {
  isDirty: (tabId: string) => useFileEditStore().isDirty(tabId),
  badge: (tab: { id: string }) =>
    useFileEditStore().isDirty(tab.id)
      ? { icon: 'circle-filled', tooltip: t('common.state.unsavedChanges.status') }
      : null,
};

const SPACE_TAB_KINDS: TabKindRegistry<SpaceTabKind, TabRecord, TabIcon, PaletteColor, MenuItem> = {
  'repo-graph': {
    mode: SPACE_TAB_KIND_MODE['repo-graph'],
    title: (tab) =>
      useCodeReposStore().codeRepoRecord(tab.workspaceId ?? '')?.name ?? t('common.graph.label'),
    icon: () => 'source-control',
    railColor: repoRailColor,
    defaultState: (): RepoGraphTabState => defaultRepoGraphTabState(),
    // Never reached (`pinned: true` refuses duplication), but a real default beats `{}` for
    // consistency.
    duplicateState: (_tab: RepoGraphTabRecord): RepoGraphTabState => defaultRepoGraphTabState(),
    dropResources: noDrop,
    menuExtras: () => [],
    parseState: parseStateWith(repoGraphTabStateSchema),
    pinned: true,
    keepMounted: true,
  },
  // One opened repository file, in Monaco, with the task Files tree's seti icon.
  'repo-file': {
    mode: SPACE_TAB_KIND_MODE['repo-file'],
    title: repoFileTitle,
    icon: (tab) => ({ filePath: tab.path }),
    railColor: repoRailColor,
    defaultState: (): RepoFileTabState => defaultRepoFileTabState(),
    duplicateState: (tab: RepoFileTabRecord): RepoFileTabState => ({ ...tab.state }),
    // Disposes the live editor widget and cached model; only a real close reaches this, not a tab
    // switch.
    dropResources: (tabId) => dropRepoFileTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoFileTabStateSchema),
    ...dirtyMarks,
  },
  // File outside every imported repository (`path` absolute): basename title, no rail colour.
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
    ...dirtyMarks,
  },
  // HEAD-vs-worktree diff from "Open changes": read-only, like 'repo-file'.
  'repo-diff': {
    mode: SPACE_TAB_KIND_MODE['repo-diff'],
    title: repoDiffTitle,
    icon: () => 'git-compare',
    railColor: repoRailColor,
    defaultState: (): RepoDiffTabState => defaultRepoDiffTabState(),
    // A commit diff's revision pair must survive duplication; `{}` would turn it into a
    // HEAD-vs-worktree diff.
    duplicateState: (tab: RepoDiffTabRecord): RepoDiffTabState => ({ ...tab.state }),
    dropResources: (tabId) => dropRepoDiffTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoDiffTabStateSchema),
  },
  // One commit's changed-file set: read-only, like 'repo-diff'.
  'repo-multi-diff': {
    mode: SPACE_TAB_KIND_MODE['repo-multi-diff'],
    title: repoMultiDiffTitle,
    icon: () => 'diff-multiple',
    railColor: repoRailColor,
    // Placeholder satisfying TabKindDef; openRepoMultiDiffTab supplies the real files/revision
    // pair.
    defaultState: (): RepoMultiDiffTabState =>
      defaultRepoMultiDiffTabState([], { left: '', right: '', leftLabel: '', rightLabel: '' }),
    // files/review are copied fresh so editing the duplicate cannot reach the original.
    duplicateState: (tab: RepoMultiDiffTabRecord): RepoMultiDiffTabState => ({
      ...tab.state,
      files: [...tab.state.files],
      review: tab.state.review ? { ...tab.state.review } : null,
    }),
    dropResources: (tabId) => dropRepoMultiDiffTab(tabId),
    menuExtras: () => [],
    parseState: parseStateWith(repoMultiDiffTabStateSchema),
  },
  // Embedded shell at a worktree's directory, rendered with @xterm/xterm; a launch label wins over
  // the cwd basename.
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
