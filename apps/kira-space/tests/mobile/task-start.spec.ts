import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { boardWith, idOf, openTaskByRoute, posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneStartTask: the same start, from the phone's task screen.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';
const start = t('task-orchestrator-start');

const board = (state: string) => boardWith(FIX, state);

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: true };
});

test('contract: Start posts the flow test args once with a key and opens the terminal', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = board('off');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await page.locator(start).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/start').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/start');
  const want = contract<Record<string, string>>('mobile-task', 'args:POST /api/ade/tasks/start');
  expect(Object.keys(JSON.parse(call?.body ?? '{}'))).toEqual(Object.keys(want));
  expect(JSON.parse(call?.body ?? '{}')).toEqual({ taskId: idOf(FIX) });
  expect(call?.key).not.toBe('');
  await expect(page).toHaveURL(new RegExp(`/terminal/s-${idOf(FIX)}$`));
});

test('without agent input the hint replaces the button', async ({ page, server, app }) => {
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = board('off');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(start)).toHaveCount(0);
  await expect(page.locator(t('permission-hint'))).toContainText('Starting agents is off');
});

test('a live orchestrator shows nothing', async ({ page, server, app }) => {
  server.state.replies.board = board('live');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(start)).toHaveCount(0);
  await expect(page.locator(t('permission-hint'))).toHaveCount(0);
});

test('Start sits inside the task head', async ({ page, server, app }) => {
  server.state.replies.board = board('off');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${t('task-head')} ${start}`)).toBeVisible();
});
