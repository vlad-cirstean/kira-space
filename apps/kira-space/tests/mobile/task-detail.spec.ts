import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute, pairedWithBoard } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneTaskDetail: the task screen shows what the flow test built.

const t = (id: string) => `[data-testid="${id}"]`;
const board = () => contract('mobile-task', 'http:GET /api/ade/board#task-detail');
const FIX = 'Fix login';

test.beforeEach(async ({ server, app: _app }) => {
  pairedWithBoard(server, board());
  server.state.replies.sessions = contract('mobile-task', 'http:GET /api/ade/sessions#task-detail');
  server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
});

for (const agentInput of [false, true]) {
  test(`the Terminal link is ${agentInput ? 'offered' : 'absent'} when agent input is ${agentInput ? 'on' : 'off'}`, async ({
    page,
    server,
    app,
  }) => {
    server.state.permissions = { write: true, agentInput };
    server.state.agentInputGlobal = agentInput;
    await app();
    await openTaskByRoute(page, server.url, FIX);
    await expect(page.locator(t('plan-session'))).not.toHaveCount(0);
    await expect(page.locator(t('plan-terminal'))).toHaveCount(agentInput ? 1 : 0);
  });
}

test('a task that left the board shows the gone state with a way back', async ({
  page,
  server,
  app,
}) => {
  await app();
  await page.goto(`${server.url}task/missing`);
  await expect(page.locator(t('task-gone'))).toBeVisible();
  await page.locator(`${t('task-gone')} a`).click();
  await expect(page).toHaveURL(/\/plan$/);
});

test('a branch row holding a session shows its sessions mark, a row without one none', async ({
  page,
  server,
  app,
}) => {
  const b = board() as {
    tasks: { id: string; branchIds: string[] }[];
    branches: { id: string; taskId: string }[];
  };
  for (const task of b.tasks)
    task.branchIds = b.branches.filter((x) => x.taskId === task.id).map((x) => x.id);
  server.state.replies.board = b;
  const sessions = contract<{ sessions: { branchId: string }[] }>(
    'mobile-task',
    'http:GET /api/ade/sessions#task-detail',
  );
  const held = sessions.sessions[0]?.branchId;
  if (!held) throw new Error('contract session has no branch');
  const row = `${t('phone-branch')}[data-branch-id="${held}"]`;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${row} ${t('phone-branch-sessions')}`)).toHaveAttribute(
    'data-state',
    'open',
  );
  server.state.replies.sessions = { sessions: [] };
  await page.reload();
  await expect(page.locator(row)).toBeVisible();
  await expect(page.locator(`${row} ${t('phone-branch-sessions')}`)).toHaveCount(0);
});
