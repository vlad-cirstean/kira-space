import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneTaskDetail: the task screen shows what the flow test built.

const t = (id: string) => `[data-testid="${id}"]`;
const board = () => contract('mobile-task', 'http:GET /api/ade/board#task-detail');
const FIX = 'Fix login';

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = board();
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
