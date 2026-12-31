import { withShelved } from '@ade/board/shelf';
import { boardKey, taskReviewPrefix } from '@ade/readQueries';
import type { Board, Shelf } from '@ade/wire';
import type { ReviewCommentState } from '@kira/git-ipc';
import { newUuid } from '@shared/ids';
import { useMutation, useQueryClient } from '@tanstack/vue-query';
import { optimisticUpdate } from '@workbench/behaviour/optimistic';
import type { CodedError } from '@workbench/bridge/codedError';
import { adeWriter } from '../api/adeWriter';
import { useAuthStore } from './auth';

/** A retry of the same intent reuses the key, so the server runs it once. */
export const newIntentKey = (): string => newUuid();

const PERMISSION_CODES = new Set(['E_WRITE_OFF', 'E_AGENT_INPUT_OFF']);

export function useAdeWrites() {
  const queryClient = useQueryClient();
  const auth = useAuthStore();
  const invalidate = (...keys: (readonly string[])[]) => {
    for (const queryKey of keys) void queryClient.invalidateQueries({ queryKey, exact: true });
  };
  // A lost response retries with the same key; other failures are the user's to retry.
  const retry = (count: number, err: unknown) =>
    count < 2 && (err as CodedError).code === 'E_NETWORK';
  const onError = (err: unknown) => {
    // The desktop may have switched a permission off since the phone last asked.
    if (PERMISSION_CODES.has((err as CodedError).code ?? '')) void auth.refreshMe();
  };

  const captureTask = useMutation({
    mutationFn: (v: { title: string; key: string }) => adeWriter.captureTask(v.title, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  type ShelveVars = { taskId: string; shelf: Shelf; beforeId: string; key: string };
  const shelveOptimistic = optimisticUpdate<Board, ShelveVars>(queryClient, boardKey, withShelved, {
    invalidate: 'settled',
  });
  const shelveTask = useMutation({
    mutationFn: (v: ShelveVars) => adeWriter.shelveTask(v.taskId, v.shelf, v.beforeId, v.key),
    retry,
    ...shelveOptimistic,
    onError: (err, v, ctx) => {
      shelveOptimistic.onError(err, v, ctx);
      onError(err);
    },
  });

  const setTaskStatus = useMutation({
    mutationFn: (v: { taskId: string; status: string; key: string }) =>
      adeWriter.setTaskStatus(v.taskId, v.status, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const setTaskDone = useMutation({
    mutationFn: (v: { taskId: string; done: boolean; key: string }) =>
      adeWriter.setTaskDone(v.taskId, v.done, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const ackSandboxDenial = useMutation({
    mutationFn: (v: { taskId: string; key: string }) => adeWriter.ackSandboxDenial(v.taskId, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const attachWorktree = useMutation({
    mutationFn: (v: { taskId: string; codeRepoId: string; path: string; key: string }) =>
      adeWriter.attachWorktree(v.taskId, v.codeRepoId, v.path, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const startTask = useMutation({
    mutationFn: (v: { taskId: string; key: string }) => adeWriter.startTask(v.taskId, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const sendReply = useMutation({
    mutationFn: (v: { sessionId: string; message: string; key: string }) =>
      adeWriter.sendReply(v.sessionId, v.message, v.key),
    retry,
    onError,
  });

  const invalidateReview = () => void queryClient.invalidateQueries({ queryKey: taskReviewPrefix });

  const setReviewCommentState = useMutation({
    mutationFn: (v: { branchId: string; id: string; state: ReviewCommentState; key: string }) =>
      adeWriter.setReviewCommentState(v.branchId, v.id, v.state, v.key),
    retry,
    onError,
    onSettled: invalidateReview,
  });

  const replyReviewComment = useMutation({
    mutationFn: (v: { branchId: string; id: string; text: string; key: string }) =>
      adeWriter.replyReviewComment(v.branchId, v.id, v.text, v.key),
    retry,
    onError,
    onSettled: invalidateReview,
  });

  const sendReviewComments = useMutation({
    mutationFn: (v: { branchId: string; key: string }) =>
      adeWriter.sendReviewComments(v.branchId, v.key),
    retry,
    onError,
    onSettled: invalidateReview,
  });

  return {
    captureTask,
    shelveTask,
    setTaskStatus,
    setTaskDone,
    ackSandboxDenial,
    attachWorktree,
    startTask,
    sendReply,
    setReviewCommentState,
    replyReviewComment,
    sendReviewComments,
  };
}
