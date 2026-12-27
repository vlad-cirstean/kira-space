import { ICON } from '@theme/icons';
import type { BranchTagKind } from '../board/actions';

// Codicon per tag state and action. Shared with the mobile app (PhoneBranchRow).
export interface Glyph {
  icon: string;
  urgent?: boolean;
  rotating?: boolean;
}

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
