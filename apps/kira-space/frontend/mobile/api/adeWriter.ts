import type { Shelf, Task } from '@ade/wire';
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
  setTaskStatus: (taskId: string, status: string, waitingOn: string, key: string) =>
    postJson<{ taskId: string; status: string; waitingOn: string }>(
      '/api/ade/tasks/status',
      { taskId, status, waitingOn },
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
};
