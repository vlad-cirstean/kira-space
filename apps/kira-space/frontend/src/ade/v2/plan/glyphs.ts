import { ICON } from '@theme/icons';
import type { BranchAction, BranchActionKind, BranchTagKind, TaskTagKind } from '../board/actions';

// Codicon per tag state and action. Shared with the mobile app (PhoneBranchRow).
export interface Glyph {
  icon: string;
  urgent?: boolean;
  rotating?: boolean;
}

export const TASK_TAG_GLYPH: Record<TaskTagKind, Glyph> = {
  status: { icon: 'circle-filled' },
  merged: { icon: 'git-merge' },
  noTracking: { icon: 'circle-slash' },
  review: { icon: 'eye' },
};

export const BRANCH_TAG_GLYPH: Record<BranchTagKind, Glyph> = {
  worktreeBusy: { icon: ICON.settings },
  worktreeFailed: { icon: 'error', urgent: true },
  notCreated: { icon: 'circle-large-outline' },
  preparing: { icon: ICON.settings },
  setupFailed: { icon: 'error', urgent: true },
  merged: { icon: 'git-merge' },
  parked: { icon: 'circle-slash' },
  review: { icon: 'eye' },
  reviewConflict: { icon: 'flame', urgent: true },
  conflict: { icon: 'flame', urgent: true },
  rebaseConflicts: { icon: 'flame', urgent: true },
  rebasePending: { icon: 'history', urgent: true },
  rebaseInProgress: { icon: 'debug-pause', urgent: true },
  baseMissing: { icon: 'debug-disconnect', urgent: true },
  notPushed: { icon: 'cloud-upload' },
  remoteAhead: { icon: 'cloud-download' },
  behind: { icon: 'arrow-down' },
  sharesFiles: { icon: 'files' },
  waiting: { icon: 'watch' },
  baseAttention: { icon: 'warning' },
  checking: { icon: 'loading', rotating: true },
  checkFailed: { icon: 'question' },
  clean: { icon: 'check' },
};

export const ATTACH_GLYPH: Record<'detached' | 'shared', Glyph> = {
  detached: { icon: 'git-commit' },
  shared: { icon: 'link' },
};

export const BRANCH_ACTION_ICON: Record<BranchActionKind, string> = {
  forcePush: 'repo-force-push',
  rebase: 'repo-sync',
  queue: 'list-ordered',
  changeBase: 'git-branch',
  abortRebase: 'debug-stop',
  seeError: 'bug',
  start: 'debug-start',
};

/** Status cluster holds at most 3 icons: tag + 2 actions, or tag + 1 action + More. */
export function rowActionSplit(actions: readonly BranchAction[]): {
  shown: BranchAction[];
  overflow: BranchAction[];
} {
  return actions.length <= 2
    ? { shown: [...actions], overflow: [] }
    : { shown: actions.slice(0, 1), overflow: actions.slice(1) };
}
