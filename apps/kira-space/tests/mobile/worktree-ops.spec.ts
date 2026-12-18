import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { idOf, openTaskByRoute } from './support/taskRoute';

// Phone half of the worktree row state: the branch tag shows creating, removing and the failure.
// Contract ade-worktree-ops; backend half flows/adeflow TestArchiveOneRepoFails.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

interface BoardFx {
  tasks: { id: string; branchIds: string[] }[];
  branches: {
    id: string;
    taskId: string;
    name: string;
    worktreeOp?: string;
    worktreeError?: string;
  }[];
}

const failedRow = contract<{ worktreeError?: string }[]>(
  'ade-worktree-ops',
  'AdeTaskBoard.Board.branches',
).find((r) => r.worktreeError);

const states = [
  { patch: { worktreeOp: 'creating' }, text: 'Creating worktree' },
  { patch: { worktreeOp: 'removing' }, text: 'Removing worktree' },
  { patch: { worktreeError: failedRow?.worktreeError ?? '' }, text: 'Worktree failed' },
];

for (const { patch, text } of states) {
  test(`a branch row shows "${text}"`, async ({ page, server, app }) => {
    server.state.auth = 'ok';
    server.state.permissions = { write: true, agentInput: false };
    const board = structuredClone(
      contract<BoardFx>('mobile-task', 'http:GET /api/ade/board#task-detail'),
    );
    const row = board.branches.find((b) => b.taskId === idOf(FIX) && b.name !== '');
    if (!row) throw new Error('task has no created branch');
    Object.assign(row, patch);
    board.tasks.find((x) => x.id === row.taskId)?.branchIds.push(row.id);
    server.state.replies.board = board;
    server.state.replies.sessions = contract(
      'mobile-task',
      'http:GET /api/ade/sessions#task-detail',
    );
    server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
    await app();
    await openTaskByRoute(page, server.url, FIX);
    await expect(page.locator(t('phone-branch-tag')).first()).toHaveText(text);
  });
}
