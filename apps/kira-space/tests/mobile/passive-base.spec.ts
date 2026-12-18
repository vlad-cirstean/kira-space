import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';

// A rebase moves a row's base with no tool call: the phone row names the followed base, and shows
// nothing for a base on main. Contract ade-passive-base; backend half: flows/adeflow
// passivebase_test.go (TestPassiveBase).

const t = (id: string) => `[data-testid="${id}"]`;
type Board = {
  tasks: { id: string; title: string; branchIds: string[] }[];
  branches: { id: string; taskId: string; base: string; baseInferred?: boolean }[];
};
interface Fx {
  base: string;
  baseInferred?: boolean;
}

function boardWith(key: 'rebased' | 'onMain'): Board {
  const [fx] = contract<Fx[]>('ade-passive-base', `AdeTaskService.Board#${key}`);
  if (!fx) throw new Error('contract has no row');
  const b = structuredClone(
    contract<Board>('mobile-attach-worktree', 'http:GET /api/ade/board#unattached'),
  );
  for (const br of b.branches) {
    br.base = fx.base;
    br.baseInferred = fx.baseInferred;
  }
  // The contract masks the task's branch ids.
  for (const task of b.tasks)
    task.branchIds = b.branches.filter((x) => x.taskId === task.id).map((x) => x.id);
  return b;
}

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
});

test('contract: a branch rebased onto another row reads its inferred base', async ({
  page,
  server,
  app,
}) => {
  const b = boardWith('rebased');
  server.state.replies.board = b;
  await app();
  const id = b.tasks.find((x) => x.title === 'Fix login')?.id ?? '';
  await page.goto(`${server.url}task/${encodeURIComponent(id)}`);
  await expect(page.locator(t('phone-branch-inferred')).first()).toHaveText(
    'Base feat/parent, inferred',
  );
});

test('contract: a branch back on main shows no inferred base', async ({ page, server, app }) => {
  const b = boardWith('onMain');
  server.state.replies.board = b;
  await app();
  const id = b.tasks.find((x) => x.title === 'Fix login')?.id ?? '';
  await page.goto(`${server.url}task/${encodeURIComponent(id)}`);
  await expect(page.locator(t('task-title'))).toHaveText('Fix login');
  await expect(page.locator(t('phone-branch-inferred'))).toHaveCount(0);
});
