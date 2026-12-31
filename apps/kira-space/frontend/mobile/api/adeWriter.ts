import type { Shelf, Task } from '@ade/wire';
import type { ReviewCommentState } from '@kira/git-ipc';
import { postJson } from './http';

export const adeWriter = {
  captureTask: (title: string, key: string) =>
    postJson<Task>('/api/ade/later/items', { title }, { idempotencyKey: key }),
  shelveTask: (taskId: string, shelf: Shelf, beforeId: string, key: string) =>
    postJson<Record<string, never>>(
      '/api/ade/shelf/move',
      { taskId, shelf, beforeId },
      { idempotencyKey: key },
    ),
  setTaskStatus: (taskId: string, status: string, key: string) =>
    postJson<{ taskId: string; status: string }>(
      '/api/ade/tasks/status',
      { taskId, status },
      { idempotencyKey: key },
    ),
  setTaskDone: (taskId: string, done: boolean, key: string) =>
    postJson<{ taskId: string; done: boolean }>(
      '/api/ade/tasks/done',
      { taskId, done },
      { idempotencyKey: key },
    ),
  ackSandboxDenial: (taskId: string, key: string) =>
    postJson<Record<string, never>>(
      '/api/ade/tasks/sandbox/ack',
      { taskId },
      { idempotencyKey: key },
    ),
  attachWorktree: (taskId: string, codeRepoId: string, path: string, key: string) =>
    postJson<Record<string, never>>(
      '/api/ade/worktrees/attach',
      { taskId, codeRepoId, path },
      { idempotencyKey: key },
    ),
  startTask: (taskId: string, key: string) =>
    postJson<{ sessionId: string }>('/api/ade/tasks/start', { taskId }, { idempotencyKey: key }),
  sendReply: (sessionId: string, message: string, key: string) =>
    postJson<Record<string, never>>(
      `/api/agent/sessions/${encodeURIComponent(sessionId)}/send`,
      { message },
      { idempotencyKey: key },
    ),
  setReviewCommentState: (branchId: string, id: string, state: ReviewCommentState, key: string) =>
    postJson<Record<string, never>>(
      '/api/ade/review-comments/state',
      { branchId, id, state },
      { idempotencyKey: key },
    ),
  replyReviewComment: (branchId: string, id: string, text: string, key: string) =>
    postJson<unknown>(
      '/api/ade/review-comments/reply',
      { branchId, id, text },
      { idempotencyKey: key },
    ),
  sendReviewComments: (branchId: string, key: string) =>
    postJson<{ count: number }>(
      '/api/ade/review-comments/send',
      { branchId },
      { idempotencyKey: key },
    ),
};
