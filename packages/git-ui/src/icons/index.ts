export const ACTION_ICONS = {
  refresh: 'refresh',
  search: 'search',
  copy: 'copy',
  chevronRight: 'chevron-right',
  back: 'chevron-left',
  renameArrow: 'arrow-small-right',
  commits: 'git-commit',
  files: 'files',
  listTree: 'list-tree',
  listFlat: 'list-flat',
  diffSingle: 'diff',
  diffMultiple: 'diff-multiple',
  comments: 'comment-discussion',
  remove: 'trash',
  clearAll: 'clear-all',
  swap: 'arrow-swap',
} as const;

export type IconAction = keyof typeof ACTION_ICONS;

/** Separate from `ACTION_ICONS`: these decorate a `DecorationRef` kind, not an action. */
export const BADGE_ICONS = {
  localBranch: 'git-branch',
  remoteBranch: 'cloud',
  tag: 'tag',
  stash: 'archive',
} as const;

/** Separate from `ACTION_ICONS`: these decorate a surface, not an action a click performs. */
export const STATE_ICONS = {
  repo: 'repo',
  chevronDown: 'chevron-down',
  openFolder: 'folder-opened',
  warning: 'warning',
  commit: 'git-commit',
} as const;

/** Decorates a `RefsPopover.vue` tab; separate from `ACTION_ICONS` for the same reason. */
export const PICKER_TAB_ICONS = {
  branches: 'git-branch',
  tags: 'tag',
  stashes: 'archive',
  worktrees: 'multiple-windows',
} as const;
