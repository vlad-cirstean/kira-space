import type { ReviewComment, ReviewCommentState } from '@kira/git-ipc';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { tryOnScopeDispose } from '@vueuse/core';
import { queryClient } from '@workbench/state/queryClient';
import { computed } from 'vue';
import { control } from '../../../bridge/control';
import { gitCall } from '../../../repo/git/gitCall';
import { useGitRepoHold } from '../../../repo/git/repoHolds';
import { notifyReviewRepaint, onReviewRepaint } from '../../../repo/git/reviewRepaint';
import type { ReviewWindowTarget } from '../wire';

const commentsKey = (gitRepoId: string, branch: string) =>
  ['reviewComments', gitRepoId, branch] as const;

/** A comment repaint, or a backend comment change on this branch, refetches them. */
export function useReviewComments(target: () => ReviewWindowTarget) {
  const hold = useGitRepoHold(() => target().gitRepoId);
  const key = computed(() => commentsKey(target().gitRepoId, target().branch));
  const query = useQuery({
    queryKey: key,
    queryFn: async (): Promise<readonly ReviewComment[]> => {
      const t = target();
      await hold.ready();
      const res = await gitCall('review.comment.list', {
        repoId: t.gitRepoId,
        branch: t.branch,
      });
      return res.comments;
    },
  });
  tryOnScopeDispose(
    onReviewRepaint((e) => {
      if (
        e.kind === 'comments' &&
        e.repoId === target().gitRepoId &&
        e.branch === target().branch
      ) {
        void queryClient.invalidateQueries({ queryKey: key.value });
      }
    }),
  );
  // Agent replies, restores and other windows' writes arrive as review events, not local repaints.
  tryOnScopeDispose(
    control.onAdeTaskReview((e) => {
      const t = target();
      const named = e.gitRepoId === t.gitRepoId && e.branch === t.branch;
      if (!named && e.branchId !== t.branchId) return;
      void queryClient.invalidateQueries({ queryKey: key.value });
      notifyReviewRepaint({ kind: 'comments', repoId: t.gitRepoId, branch: t.branch });
    }),
  );
  const setState = useMutation({
    mutationFn: async (a: { id: string; state: ReviewCommentState }) => {
      const t = target();
      await hold.ready();
      await gitCall('review.comment.setState', {
        repoId: t.gitRepoId,
        branch: t.branch,
        id: a.id,
        state: a.state,
      });
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: key.value }),
  });
  return { query, setState, refresh: () => queryClient.invalidateQueries({ queryKey: key.value }) };
}
