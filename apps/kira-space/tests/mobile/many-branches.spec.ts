import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute, pairedWithBoard } from './support/taskRoute';

// Phone half of flows/adeflow TestManyBranches (contract ade-many-branches): the task screen folds
// the temp branches and opens them on tap.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

interface BoardFx {
  tasks: { id: string; title: string; branchIds: string[] }[];
  branches: { id: string; taskId: string; codeRepoId: string }[];
}

// The task-detail board with the task's branches swapped for the many-branches rows.
function manyBoard(key: string): BoardFx {
  const b = structuredClone(
    contract<BoardFx>('mobile-task', 'http:GET /api/ade/board#task-detail'),
  );
  const task = b.tasks.find((x) => x.title === FIX);
  const own = b.branches.find((x) => x.taskId === task?.id);
  if (!task || !own) throw new Error('task-detail board lacks the task');
  const rows = contract<{ id: string; name: string }[]>('ade-many-branches', key).filter(
    (r) => r.name !== '',
  );
  b.branches = [
    ...b.branches.filter((x) => x.taskId !== task.id),
    // The contract masks ids: rows are told apart by order.
    ...rows.map((r, i) => ({
      ...r,
      id: `b_many${i}`,
      taskId: task.id,
      codeRepoId: own.codeRepoId,
    })),
  ];
  task.branchIds = rows.map((_, i) => `b_many${i}`);
  return b;
}

const names = (page: import('@playwright/test').Page) =>
  page.locator(`${t('phone-branch')} ${t('phone-branch-name')}`).allTextContents();

test('a task with many branches folds the temp ones and opens them on tap', async ({
  page,
  server,
  app,
}) => {
  pairedWithBoard(server, manyBoard('AdeTaskService.Board#before'));
  server.state.replies.sessions = { sessions: [] };
  server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  const fold = page.locator(t('ade-branch-fold'));
  await expect(fold).toHaveText('5 more');
  expect((await names(page)).map((n) => n.trim())).toEqual(['feat/main', 'feat/t3']);
  await fold.tap();
  await expect(fold).toHaveText('Show less');
  expect((await names(page)).map((n) => n.trim())).toEqual([
    'feat/main',
    'feat/t1',
    'feat/t2',
    'feat/t3',
    'feat/t4',
    'feat/t5',
    'feat/t6',
  ]);
});
