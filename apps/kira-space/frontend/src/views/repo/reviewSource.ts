/**
 * Where the review layer reads and writes, one source per diff tab: committed sources call
 * `GitService`, the working one the uncommitted-review methods.
 */

import type {
  DiffHunk,
  FileDiffBody,
  LineRange,
  ResultOf,
  ReviewComment,
  ReviewCommentKind,
  ReviewCommentState,
} from '@kira/git-ipc';
import { t } from '@theme/i18n';
import { isConflict } from '@workbench/bridge/codedError';
import { logError } from '@workbench/bridge/log';
import type { HostCommentTarget } from '../../ade/v2/review/useHostLineComment';
import { invalidateReviewWorking } from '../../ade/v2/review/useReviewWorking';
import type { ReviewWindowTarget } from '../../ade/v2/wire';
import { control } from '../../bridge/control';
import { gitCall } from '../../repo/git/gitCall';
import { type GitRepoHold, holdGitRepo } from '../../repo/git/repoHolds';
import { notifyReviewRepaint, onReviewRepaint } from '../../repo/git/reviewRepaint';

interface ReviewDiffLoad {
  readonly hunks: readonly DiffHunk[];
  readonly bodyKind: FileDiffBody['kind'];
  readonly reviewedRanges: readonly LineRange[];
  readonly lineCount: number;
}

export interface ReviewSource {
  readonly branch: string;
  /** Rejects on a failed load; resolves `null` when no base branch is configured. */
  loadDiff(): Promise<ReviewDiffLoad | null>;
  loadComments(): Promise<readonly ReviewComment[]>;
  mark(range: LineRange, reviewed: boolean): Promise<void>;
  addComment(range: LineRange, body: string, kind: ReviewCommentKind): Promise<void>;
  editComment(id: string, body: string, kind: ReviewCommentKind): Promise<void>;
  setCommentState(id: string, state: ReviewCommentState): Promise<void>;
  removeComment(id: string): Promise<void>;
  /** The change request a compose may post a line comment to; absent when none. */
  hostComment?(): HostCommentTarget | null;
  /** Posts a line comment to the change request at the tab's commit. */
  postToChangeRequest?(range: LineRange, body: string): Promise<{ number: number; short: string }>;
  /** Fires `onDiff` when a mark of this file lands, `onComments` after a comment change. */
  subscribe(onDiff: () => void, onComments: () => void): () => void;
  dispose(): void;
}

export interface CommittedReviewDeps {
  readonly gitRepoId: string;
  readonly path: string;
  /**
   * Left revision: merge base in `range` mode, `reviewedAtSha` in `sinceReview` mode. A differing
   * `reviewedAtSha` reloads as `range`.
   */
  readonly leftRev: string;
  readonly review: {
    readonly branch: string;
    readonly branchTip: string;
    readonly leftLabel: string;
  };
  /** The review window's own branch change request that line comments go to. */
  readonly hostComment?: () => HostCommentTarget | null;
}

// `review.fileDiff` needs `base`, which a tab carries only as `leftRev`: re-resolve, memoised per
// (repoId, branch). Cache successes only; a rejection differs from `base: null`.
const baseMemo = new Map<string, Promise<string | null>>();

/** Runs `call` once the source's hold on the repo is open. */
async function held<T>(hold: GitRepoHold, call: () => Promise<T>): Promise<T> {
  await hold.ready;
  return call();
}

function resolveBase(hold: GitRepoHold, repoId: string, branch: string): Promise<string | null> {
  const key = `${repoId}\0${branch}`;
  let cached = baseMemo.get(key);
  if (!cached) {
    cached = held(hold, () => gitCall('review.resolveBase', { repoId, branch }))
      .then((r) => r.base)
      .catch((err) => {
        baseMemo.delete(key);
        logError('reviewSource', 'review.resolveBase failed', err);
        throw err;
      });
    baseMemo.set(key, cached);
  }
  return cached;
}

function toLoad(
  body: FileDiffBody,
  reviewedRanges: readonly LineRange[],
  lineCount: number,
): ReviewDiffLoad {
  return {
    hunks: body.kind === 'text' ? body.hunks : [],
    bodyKind: body.kind,
    reviewedRanges,
    lineCount,
  };
}

function idMutations(
  hold: () => GitRepoHold,
  gitRepoId: string,
  branch: string,
): Pick<ReviewSource, 'editComment' | 'setCommentState' | 'removeComment'> {
  return {
    async editComment(id, body, kind) {
      await held(hold(), () =>
        gitCall('review.comment.edit', { repoId: gitRepoId, branch, id, body, kind }),
      );
    },
    async setCommentState(id, state) {
      await held(hold(), () =>
        gitCall('review.comment.setState', { repoId: gitRepoId, branch, id, state }),
      );
    },
    async removeComment(id) {
      await held(hold(), () => gitCall('review.comment.remove', { repoId: gitRepoId, branch, id }));
    },
  };
}

function subscribeRepaint(
  gitRepoId: string,
  branch: string,
  path: string,
  scope: 'commit' | 'working',
  onDiff: () => void,
  onComments: () => void,
): () => void {
  return onReviewRepaint((event) => {
    if (event.repoId !== gitRepoId || event.branch !== branch) return;
    if (event.kind === 'mark') {
      if (event.scope === scope && event.paths.includes(path)) onDiff();
    } else {
      onComments();
    }
  });
}

export function committedReviewSource(deps: CommittedReviewDeps): ReviewSource {
  const { gitRepoId, path, review, hostComment } = deps;
  const { branch } = review;
  const hold = holdGitRepo(gitRepoId);
  const host: Pick<ReviewSource, 'hostComment' | 'postToChangeRequest'> = hostComment
    ? {
        hostComment,
        async postToChangeRequest(range, body) {
          const target = hostComment();
          if (!target) throw new Error(t('space.ade.review.actions.errorDisabled.body'));
          const res = await held(hold, () =>
            gitCall('changeRequest.lineComment', {
              repoId: gitRepoId,
              number: target.number,
              path,
              range,
              headSha: review.branchTip,
              body,
            }),
          );
          switch (res.kind) {
            case 'ok':
              return { number: target.number, short: target.short };
            case 'disabled':
              throw new Error(t('space.ade.review.actions.errorDisabled.body'));
            case 'unavailable':
              throw new Error(res.status.reason);
            case 'headMoved':
              throw new Error(
                t('git.review.comments.host.headMoved.error', { short: target.short }),
              );
          }
        },
      }
    : {};
  return {
    branch,
    async loadDiff() {
      const base = await resolveBase(hold, gitRepoId, branch);
      if (base === null) return null;
      const fetchDiff = (mode: 'sinceReview' | 'range'): Promise<ResultOf<'review.fileDiff'>> =>
        held(hold, () =>
          gitCall('review.fileDiff', { repoId: gitRepoId, branch, base, path, mode }),
        );
      let result = await fetchDiff('sinceReview');
      if (result.reviewedAtSha !== null && result.reviewedAtSha !== deps.leftRev) {
        result = await fetchDiff('range');
      }
      return toLoad(result.body, result.reviewedRanges, result.lineCount);
    },
    async loadComments() {
      const { comments } = await held(hold, () =>
        gitCall('review.comment.list', { repoId: gitRepoId, branch, at: review.branchTip }),
      );
      // The list spans every file and both origins; a stray one would paint a phantom glyph at the
      // same line number.
      return comments.filter((c) => c.path === path && c.origin !== 'working');
    },
    async mark(range, reviewed) {
      await held(hold, () =>
        gitCall('review.mark', { repoId: gitRepoId, branch, path, reviewed, ranges: [range] }),
      );
    },
    async addComment(range, body, kind) {
      await held(hold, () =>
        gitCall('review.comment.add', {
          repoId: gitRepoId,
          branch,
          path,
          at: review.branchTip,
          range,
          body,
          kind,
        }),
      );
    },
    ...idMutations(() => hold, gitRepoId, branch),
    ...host,
    subscribe: (onDiff, onComments) =>
      subscribeRepaint(gitRepoId, branch, path, 'commit', onDiff, onComments),
    dispose() {
      hold.release();
    },
  };
}

export function workingReviewSource(args: {
  readonly target: ReviewWindowTarget;
  readonly path: string;
  /**
   * Hash of the worktree text the editor shows; the server refuses a write if the file moved on.
   */
  readonly shownHash: () => string | undefined;
  /** A mark the server refused because the file changed; the view was reloaded. */
  readonly onMarkRefused: () => void;
}): ReviewSource {
  const { target, path, shownHash, onMarkRefused } = args;
  const { gitRepoId, branch, branchId } = target;
  let hold: GitRepoHold | null = null;
  const lease = (): GitRepoHold => {
    hold ??= holdGitRepo(gitRepoId);
    return hold;
  };
  // On E_CONFLICT the diff query re-reads, rewriting the editor's text, hunks and hash together.
  const reloadOnConflict = async (write: () => Promise<unknown>): Promise<void> => {
    try {
      await write();
    } catch (err) {
      if (isConflict(err)) void invalidateReviewWorking();
      throw err;
    }
  };
  return {
    branch,
    async loadDiff() {
      const r = await control.adeTaskReviewWorkingFile({ branchId, path });
      return toLoad(r.body, r.reviewedRanges, r.lineCount);
    },
    async loadComments() {
      const { comments } = await control.adeTaskReviewWorkingComments({ branchId });
      // A removed comment has no line here; the Comments pane still lists it.
      return comments.filter(
        (c) =>
          c.path === path &&
          c.origin === 'working' &&
          (c.anchor === 'exact' || c.anchor === 'projected'),
      );
    },
    async mark(range, reviewed) {
      const hash = shownHash();
      try {
        await reloadOnConflict(() =>
          control.adeTaskReviewWorkingMark({
            branchId,
            paths: [path],
            reviewed,
            ranges: [range],
            ...(hash === undefined ? {} : { contentHashes: { [path]: hash } }),
          }),
        );
      } catch (err) {
        if (isConflict(err)) onMarkRefused();
        throw err;
      }
      notifyReviewRepaint({
        kind: 'mark',
        scope: 'working',
        repoId: gitRepoId,
        branch,
        paths: [path],
      });
    },
    async addComment(range, body, kind) {
      await reloadOnConflict(() =>
        control.adeTaskReviewWorkingCommentAdd({
          branchId,
          path,
          range,
          body,
          kind,
          contentHash: shownHash(),
        }),
      );
      notifyReviewRepaint({ kind: 'comments', repoId: gitRepoId, branch });
    },
    ...idMutations(lease, gitRepoId, branch),
    subscribe: (onDiff, onComments) =>
      subscribeRepaint(gitRepoId, branch, path, 'working', onDiff, onComments),
    dispose() {
      hold?.release();
      hold = null;
    },
  };
}
