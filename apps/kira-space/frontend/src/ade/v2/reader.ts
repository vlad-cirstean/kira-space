import type { InjectionKey } from 'vue';
import { inject } from 'vue';
import type {
  ArchivedTask,
  Board,
  ChangeRequestsResult,
  HistoryResult,
  HostProviders,
  LogPage,
  ReadLogArgs,
  Repo,
  SessionsResult,
  TaskArgs,
  TaskReviewComments,
  TaskTimeline,
  WorkflowsResult,
} from './wire';

/** Repo facts a read-only client needs: names only, never paths or scripts. */
type RepoName = Pick<Repo, 'codeRepoId' | 'name' | 'nickname'>;

/** Wails bindings on desktop, HTTP on the phone; writes stay on desktop `control`. */
export interface AdeReader {
  board(): Promise<Board>;
  history(): Promise<HistoryResult>;
  changeRequests(): Promise<ChangeRequestsResult>;
  sessions(): Promise<SessionsResult>;
  workflows(): Promise<WorkflowsResult>;
  repos(): Promise<{ repos: RepoName[] }>;
  readLog(args: ReadLogArgs): Promise<LogPage>;
  hostProviders(): Promise<HostProviders>;
  archivedTask(args: TaskArgs): Promise<ArchivedTask>;
  timeline(args: TaskArgs): Promise<TaskTimeline>;
  taskReviewComments(args: TaskArgs): Promise<TaskReviewComments>;
}

export const adeReaderKey: InjectionKey<AdeReader> = Symbol('adeReader');

export function useAdeReader(): AdeReader {
  const reader = inject(adeReaderKey, null);
  if (!reader)
    throw new Error('useAdeReader: reader not provided; app.provide(adeReaderKey, ...) is missing');
  return reader;
}
