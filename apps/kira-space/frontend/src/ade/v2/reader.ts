import type { InjectionKey } from 'vue';
import { inject } from 'vue';
import type {
  ArchivedTask,
  Board,
  ChangeRequestsResult,
  HostProviders,
  LogPage,
  ReadLogArgs,
  Repo,
  SessionsResult,
  TaskArgs,
  WorkflowsResult,
} from './wire';

/** Repo facts a read-only client needs: names only, never paths or scripts. */
type RepoName = Pick<Repo, 'codeRepoId' | 'name' | 'nickname'>;

/** Wails bindings on the desktop, HTTP on the phone; writes stay on the desktop `control`. */
export interface AdeReader {
  board(): Promise<Board>;
  changeRequests(): Promise<ChangeRequestsResult>;
  sessions(): Promise<SessionsResult>;
  workflows(): Promise<WorkflowsResult>;
  repos(): Promise<{ repos: RepoName[] }>;
  readLog(args: ReadLogArgs): Promise<LogPage>;
  hostProviders(): Promise<HostProviders>;
  archivedTask(args: TaskArgs): Promise<ArchivedTask>;
}

export const adeReaderKey: InjectionKey<AdeReader> = Symbol('adeReader');

export function useAdeReader(): AdeReader {
  const reader = inject(adeReaderKey, null);
  if (!reader)
    throw new Error('useAdeReader: reader not provided; app.provide(adeReaderKey, ...) is missing');
  return reader;
}
