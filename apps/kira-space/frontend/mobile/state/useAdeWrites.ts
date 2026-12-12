import { withShelved } from '@ade/board/shelf';
import { boardKey, sessionsKey } from '@ade/readQueries';
import type { Board, Shelf } from '@ade/wire';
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

  const setTaskStep = useMutation({
    mutationFn: (v: {
      taskId: string;
      fromStepId: string;
      stepId: string;
      key: string;
      notes?: string;
    }) => adeWriter.setTaskStep(v.taskId, v.fromStepId, v.stepId, v.key, v.notes),
    retry,
    onError,
    onSettled: () => invalidate(boardKey),
  });

  const setTaskStatus = useMutation({
    mutationFn: (v: { taskId: string; status: string; waitingOn: string; key: string }) =>
      adeWriter.setTaskStatus(v.taskId, v.status, v.waitingOn, v.key),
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

  const startRun = useMutation({
    mutationFn: (v: { taskId: string; fromStepId: string; key: string }) =>
      adeWriter.startRun(v.taskId, v.fromStepId, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey, sessionsKey),
  });

  const launchStep = useMutation({
    mutationFn: (v: { taskId: string; fromStepId: string; key: string }) =>
      adeWriter.launchStep(v.taskId, v.fromStepId, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey, sessionsKey),
  });

  const sendReply = useMutation({
    mutationFn: (v: { sessionId: string; message: string; key: string }) =>
      adeWriter.sendReply(v.sessionId, v.message, v.key),
    retry,
    onError,
  });

  const takeOver = useMutation({
    mutationFn: (v: { sessionId: string; key: string }) => adeWriter.takeOver(v.sessionId, v.key),
    retry,
    onError,
    onSettled: () => invalidate(boardKey, sessionsKey),
  });

  return {
    captureTask,
    shelveTask,
    setTaskStep,
    setTaskStatus,
    setTaskDone,
    startRun,
    launchStep,
    sendReply,
    takeOver,
  };
}
