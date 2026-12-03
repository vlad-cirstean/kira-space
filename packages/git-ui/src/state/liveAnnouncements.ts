/** Pure text for the polite live region; `App.vue` owns only when to set it. */
import { shortSha } from '@kira/git-core';
import type { CheckoutPreflight, OpErrorKind, OpResult, StashEntry } from '@kira/git-ipc';
import { joinSentences, type MessageKey, t } from '@theme/i18n';
import { formatCount } from '@workbench/behaviour/format';
import { customRef, type Ref } from 'vue';
import { originLabel, stashLabel } from '../lib/stashListModel.ts';

/** Notifies on every assignment, equal text included; watch with `{ deep: true }` so a repeated
 * failure still reaches the live region. */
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

/** Once fully loaded: "history fully loaded", not "0 remaining", which reads as nothing
 * happened. */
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

/** A keyboard user cannot see the toolbar spinner stop, so this is the only sign a refresh
 * finished. */
export function composeRefreshAnnouncement(totalLoaded: number): string {
  return t('git.announce.refreshed.announce', { count: totalLoaded });
}

/** Paging can take seconds and must not read as a hang. No "found" text: selection moves focus
 * and row names signal it. */
export function composeRevealSearchHitAnnouncement(outcome: 'loading' | 'notFound'): string {
  return outcome === 'loading'
    ? t('git.announce.revealLoading.announce')
    : t('git.announce.revealNotFound.announce');
}

/** A raw sha is shortened; any other target is shown as given. */
function shortTarget(target: string): string {
  return /^[0-9a-f]{20,40}$/i.test(target) ? shortSha(target) : target;
}

/** `cleanCarry` is "proceed with no prompt", not "no acknowledgement"; carried files merit a
 * sentence. */
export function composeCheckoutAnnouncement(preflight: CheckoutPreflight, target: string): string {
  const short = shortTarget(target);
  const where = preflight.detaches ? t('git.op.detachedTarget.label', { target: short }) : short;
  if (preflight.verdict === 'cleanCarry') {
    return t('git.op.checkoutCarried.announce', { where, count: preflight.carried.length });
  }
  return t('git.op.checkout.announce', { where });
}

/** Mandatory: the tree reads clean on the new branch, so this is the only place the user learns
 * where their work went. */
export function composeAutoStashAnnouncement(fileCount: number, fromBranch: string): string {
  return t('git.op.autoStash.body', { count: fileCount, branch: fromBranch });
}

/** Mandatory: the user lands in a detached HEAD they did not ask for. */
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

/** Each has a `git.op.failed.<action>.error` message. */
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

export function opFailedTitle(action: OpAction): string {
  return t(`git.op.failed.${action}.error`);
}

/** Every op failure, even a gated one that never reached git, reads: what was attempted, then
 * why not. */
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

/** Sentences and the optional first server line, so the banner and live region share one
 * composition. */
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

export function composeAutoFetchStoppedAnnouncement(kind: OpErrorKind): string {
  const stopped = t('git.op.autoFetchStopped.error', { reason: t(OP_ERROR_REASON[kind]) });
  return joinSentences(stopped, t('git.op.autoFetchResume.hint'));
}

const MAX_DETAIL_LENGTH = 200;

export function firstLine(text: string | undefined): string | undefined {
  const line = text
    ?.split('\n')
    .map((l) => l.trim())
    .find((l) => l !== '');
  if (line === undefined) return undefined;
  return line.length > MAX_DETAIL_LENGTH ? `${line.slice(0, MAX_DETAIL_LENGTH)}…` : line;
}

/** git's `No local changes to save` exits 0, so `pushed` (`ops.ts`'s stash-count comparison)
 * tells a silent no-op from success. */
export function composeStashPushAnnouncement(pushed: boolean): string {
  return t(pushed ? 'git.op.stashed.announce' : 'git.op.nothingToStash.announce');
}

/** `{0}` is a positional placeholder, so a literal `stash@{N}` cannot sit in a catalog message. */
export function stashRef(index: number | string): string {
  return `stash@{${index}}`;
}

/** `currentBranch` (omitted = unknown) adds the origin clause when it differs. `label` is
 * `stashLabel(entry)`, right for a global entry with `index` -1. */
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
