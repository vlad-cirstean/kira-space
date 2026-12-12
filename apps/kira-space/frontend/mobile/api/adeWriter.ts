import type { Shelf, Task } from '@ade/wire';
import { postJson } from './http';

export interface LaunchResult {
  sessionId: string;
}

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
  setTaskStep: (taskId: string, fromStepId: string, stepId: string, key: string, notes?: string) =>
    postJson<{ taskId: string; stepId: string }>(
      '/api/ade/tasks/step',
      { taskId, fromStepId, stepId, ...(notes === undefined ? {} : { notes }) },
      { idempotencyKey: key },
    ),
  startRun: (taskId: string, fromStepId: string, key: string) =>
    postJson<{ runIds: string[] }>(
      '/api/ade/tasks/run',
      { taskId, fromStepId },
      { idempotencyKey: key },
    ),
  launchStep: (taskId: string, fromStepId: string, key: string) =>
    postJson<LaunchResult>(
      '/api/ade/tasks/launch',
      { taskId, fromStepId },
      { idempotencyKey: key },
    ),
  sendReply: (sessionId: string, message: string, key: string) =>
    postJson<Record<string, never>>(
      `/api/agent/sessions/${encodeURIComponent(sessionId)}/send`,
      { message },
      { idempotencyKey: key },
    ),
  takeOver: (sessionId: string, key: string) =>
    postJson<LaunchResult>(
      `/api/agent/sessions/${encodeURIComponent(sessionId)}/take-over`,
      {},
      { idempotencyKey: key },
    ),
};
