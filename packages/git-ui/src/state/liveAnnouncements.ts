/** Pure text for the polite live region (Load-more, Refresh, every `ops.ts` outcome); `App.vue` owns only when to set
 *  it. A destructive action that silently does nothing is the failure mode. */
import { shortSha } from '@kira/git-core';
import type { CheckoutPreflight, OpErrorKind, OpResult, StashEntry } from '@kira/git-ipc';
import { joinSentences, type MessageKey, t } from '@theme/i18n';
import { formatCount } from '@workbench/behaviour/format';
import { customRef, type Ref } from 'vue';
import { originLabel, stashLabel } from '../lib/stashListModel.ts';

/** A string ref notifying on every assignment, equal text included; watch with `{ deep: true }` so a repeated
 *  identical failure still reaches the live region. */
export function createAnnouncementRef(): Ref<string> {
  let text = '';
  return customRef<string>((track, trigger) => ({
    get() {
      track();
      return text;
    },
    set(next) {
      text = next;
      trigger();
    },
  }));
}

/** "N more loaded, M remaining"; once fully loaded, "N more loaded, history fully loaded" (not "0 remaining", which
 *  reads as nothing happened). */
export function composeLoadMoreAnnouncement(
  added: number,
  remaining: number,
  exhausted: boolean,
): string {
  return exhausted
    ? t('git.announce.loadMoreDone.announce', { added: formatCount(added) })
    : t('git.announce.loadMore.announce', {
        added: formatCount(added),
        remaining: formatCount(remaining),
      });
}

/** Refresh action, completed: a keyboard user who cannot see the toolbar spinner stop has
 *  no other way to learn a refresh finished (or how many commits it re-walked). */
export function composeRefreshAnnouncement(totalLoaded: number): string {
  return t('git.announce.refreshed.announce', { count: totalLoaded });
}

/** `GraphViewState.revealSha` text: paging can take seconds and must not read as a hang. No "found" text: the row
 *  selection moves focus and `rowAccessibility.ts`'s name is the signal. A not-found hit (likely stale after a
 *  force-push) gets `notFound`. */
export function composeRevealSearchHitAnnouncement(outcome: 'loading' | 'notFound'): string {
  return outcome === 'loading'
    ? t('git.announce.revealLoading.announce')
    : t('git.announce.revealNotFound.announce');
}

/** A short name for `target`, the way every P6 confirmation reads it: a raw sha is shortened,
 *  anything else (a branch, tag, or remote-branch name) is shown exactly as given. */
function shortTarget(target: string): string {
  return /^[0-9a-f]{20,40}$/i.test(target) ? shortSha(target) : target;
}

/** Voices the two silent-success verdicts: `cleanCarry` is "proceed with no prompt", not "no acknowledgement";
 *  carried files merit a sentence, not a dialog. */
export function composeCheckoutAnnouncement(preflight: CheckoutPreflight, target: string): string {
  const short = shortTarget(target);
  const where = preflight.detaches ? t('git.op.detachedTarget.label', { target: short }) : short;
  if (preflight.verdict === 'cleanCarry') {
    return t('git.op.checkoutCarried.announce', { where, count: preflight.carried.length });
  }
  return t('git.op.checkout.announce', { where });
}

/** Auto-stash announcement: mandatory, since the tree reads clean on the new branch and this sentence is the only
 *  place the user learns where their work went. `fileCount` sums blocked tracked and untracked paths; `fromBranch`
 *  tags the entry. */
export function composeAutoStashAnnouncement(fileCount: number, fromBranch: string): string {
  return t('git.op.autoStash.body', { count: fileCount, branch: fromBranch });
}

/** Auto-detach announcement: mandatory, since the user lands in a detached HEAD they did not ask for. Names the
 *  branch and the worktree holding it. */
export function composeAutoDetachAnnouncement(target: string, worktreePath: string): string {
  return t('git.op.autoDetach.body', { target: shortTarget(target), path: worktreePath });
}

const OP_ERROR_REASON: Record<OpErrorKind, MessageKey> = {
  AuthFailed: 'git.op.reason.authFailed.error',
  NonFastForward: 'git.op.reason.nonFastForward.error',
  Conflict: 'git.op.reason.conflict.error',
  DirtyWorktree: 'git.op.reason.dirtyWorktree.error',
  UntrackedWouldBeOverwritten: 'git.op.reason.untrackedWouldBeOverwritten.error',
  LockHeld: 'git.op.reason.lockHeld.error',
  NotFound: 'git.op.reason.notFound.error',
  AlreadyExists: 'git.op.reason.alreadyExists.error',
  NotFullyMerged: 'git.op.reason.notFullyMerged.error',
  WorktreeConflict: 'git.op.reason.worktreeConflict.error',
  OperationInProgress: 'git.op.reason.operationInProgress.error',
  RemoteRefMissing: 'git.op.reason.remoteRefMissing.error',
  HookRejected: 'git.op.reason.hookRejected.error',
  LeaseViolation: 'git.op.reason.leaseViolation.error',
  RemoteRefUpdated: 'git.op.reason.remoteRefUpdated.error',
  NetworkFailed: 'git.op.reason.networkFailed.error',
  RemoteNotFound: 'git.op.reason.remoteNotFound.error',
  ProtectedBranch: 'git.op.reason.protectedBranch.error',
  Cancelled: 'git.op.reason.cancelled.error',
  StashConflict: 'git.op.reason.stashConflict.error',
  StashIndexConflict: 'git.op.reason.stashIndexConflict.error',
  StashUntrackedCollision: 'git.op.reason.stashUntrackedCollision.error',
  ConfirmationRequired: 'git.op.reason.confirmationRequired.error',
  WorktreeLocked: 'git.op.reason.worktreeLocked.error',
  BranchChanged: 'git.op.reason.branchChanged.error',
  Unknown: 'git.op.reason.unknown.error',
};

/** Every user-facing operation a failure can name; each has a `git.op.failed.<action>.error` message. */
export type OpAction =
  | 'checkout'
  | 'stash'
  | 'stashPop'
  | 'stashApply'
  | 'dropStash'
  | 'stashBranch'
  | 'createWorktree'
  | 'removeWorktree'
  | 'createBranch'
  | 'deleteBranch'
  | 'renameBranch'
  | 'createTag'
  | 'deleteTag'
  | 'pushTag'
  | 'deleteRemoteTag'
  | 'fetch'
  | 'pull'
  | 'push'
  | 'forcePush';

/** What was attempted, as its own sentence ("Couldn’t check out."). */
export function opFailedTitle(action: OpAction): string {
  return t(`git.op.failed.${action}.error`);
}

/** Every op failure, including one that never reached git (a gated action), reads the same: what was attempted, then
 *  why it did not happen. */
export function composeOpFailureAnnouncement(
  action: OpAction,
  error: OpFailureError | undefined,
): string {
  const { title, detail } = composeOpFailureParts(action, error);
  return detail === undefined ? title : `${title} ${detail}`;
}

export interface OpFailureError {
  readonly kind: OpErrorKind;
  readonly message: string;
  readonly remoteMessage?: string | undefined;
}

/** The announcement split into its sentences and the optional first server line, so the visible
 *  failure banner and the live region read from one composition. */
export function composeOpFailureParts(
  action: OpAction,
  error: OpFailureError | undefined,
): { readonly title: string; readonly detail: string | undefined } {
  const what = opFailedTitle(action);
  if (!error) return { title: what, detail: undefined };
  const title = joinSentences(what, t(OP_ERROR_REASON[error.kind]));
  const detail =
    error.kind === 'HookRejected'
      ? error.remoteMessage
      : error.kind === 'Unknown'
        ? error.message
        : undefined;
  return { title, detail: firstLine(detail) };
}

/** Why auto-fetch stopped, in the same wording the failure announcements use. */
export function composeAutoFetchStoppedAnnouncement(kind: OpErrorKind): string {
  const stopped = t('git.op.autoFetchStopped.error', { reason: t(OP_ERROR_REASON[kind]) });
  return joinSentences(stopped, t('git.op.autoFetchResume.hint'));
}

const MAX_DETAIL_LENGTH = 200;

/** First non-empty line of a server message, capped, or undefined when there is none. */
export function firstLine(text: string | undefined): string | undefined {
  const line = text
    ?.split('\n')
    .map((l) => l.trim())
    .find((l) => l !== '');
  if (line === undefined) return undefined;
  return line.length > MAX_DETAIL_LENGTH ? `${line.slice(0, MAX_DETAIL_LENGTH)}…` : line;
}

/** git's `No local changes to save` exits 0 with no error, so "succeeded" would be a silent no-op; `pushed` is
 *  `ops.ts`'s before/after stash-count comparison, the only way to tell them apart. */
export function composeStashPushAnnouncement(pushed: boolean): string {
  return t(pushed ? 'git.op.stashed.announce' : 'git.op.nothingToStash.announce');
}

/** A literal `stash@{N}` cannot sit in a catalog message (`{0}` is a positional placeholder). */
export function stashRef(index: number | string): string {
  return `stash@{${index}}`;
}

/** Failure reads like `composeOpFailureAnnouncement`; success is a short "Applied"/"Popped". `currentBranch` (omitted
 *  = unknown, suppresses the origin clause) adds the origin when it differs: the cross-branch reminder. `label` is
 *  `stashLabel(entry)`, not `stash@{N}` (also right for a global entry with `index` -1). */
export function composeStashAnnouncement(
  verb: 'apply' | 'pop',
  entry: StashEntry,
  result: OpResult,
  currentBranch?: string | null,
): string {
  const label = stashLabel(entry);
  const origin = currentBranch === undefined ? undefined : originLabel(entry, currentBranch);
  if (!result.ok)
    return composeOpFailureAnnouncement(verb === 'apply' ? 'stashApply' : 'stashPop', result.error);
  if (origin === undefined)
    return t(verb === 'apply' ? 'git.op.applied.announce' : 'git.op.popped.announce', { label });
  return t(verb === 'apply' ? 'git.op.appliedFrom.announce' : 'git.op.poppedFrom.announce', {
    label,
    origin,
  });
}
