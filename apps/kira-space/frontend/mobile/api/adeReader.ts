import type { AdeReader } from '@ade/reader';
import type {
  ArchivedTask,
  Board,
  ChangeRequestsResult,
  HistoryResult,
  HostProviders,
  LogPage,
  SessionsResult,
  TaskReviewComments,
  TaskTimeline,
  WorkflowsResult,
} from '@ade/wire';
import { getJson } from './http';

export const httpAdeReader: AdeReader = {
  board: () => getJson<Board>('/api/ade/board'),
  history: () => getJson<HistoryResult>('/api/ade/history'),
  changeRequests: () => getJson<ChangeRequestsResult>('/api/ade/change-requests'),
  sessions: () => getJson<SessionsResult>('/api/ade/sessions'),
  workflows: () => getJson<WorkflowsResult>('/api/ade/workflows'),
  repos: () => getJson('/api/ade/repos'),
  hostProviders: () => getJson<HostProviders>('/api/ade/hosts'),
  archivedTask: (args) => getJson<ArchivedTask>('/api/ade/archived-task', { taskId: args.taskId }),
  timeline: (args) => getJson<TaskTimeline>('/api/ade/tasks/timeline', { taskId: args.taskId }),
  taskReviewComments: (args) =>
    getJson<TaskReviewComments>('/api/ade/tasks/review-comments', { taskId: args.taskId }),
  readLog: (args) =>
    getJson<LogPage>('/api/ade/log', { kind: args.kind, id: args.id, afterSeq: args.afterSeq }),
};
