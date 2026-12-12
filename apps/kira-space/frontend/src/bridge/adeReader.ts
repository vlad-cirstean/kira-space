import type { AdeReader } from '../ade/v2/reader';
import { control } from './control';

export const controlAdeReader: AdeReader = {
  board: () => control.adeTaskBoard(),
  history: () => control.adeTaskHistory(),
  changeRequests: () => control.adeTaskChangeRequests(),
  sessions: () => control.adeTaskSessions(),
  workflows: () => control.adeTaskWorkflows(),
  repos: () => control.adeTaskRepos(),
  readLog: (args) => control.adeTaskReadLog(args),
  hostProviders: () => control.gitHostProviders(),
  archivedTask: (args) => control.adeTaskArchivedTask(args),
  timeline: (args) => control.adeTaskTimeline(args),
};
