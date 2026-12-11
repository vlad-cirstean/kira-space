import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { idOf, openTaskByRoute } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneTaskStatus: the same status write, from the phone.

const t = (id: string) => `[data-testid="${id}"]`;

const posts = (
  server: { state: { requests: { method: string; path: string; body: string; key: string }[] } },
  path: string,
) => server.state.requests.filter((r) => r.method === 'POST' && r.path === path);

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
});

test('contract: a status change posts the args the flow test sends, once, with a key', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ statusId: string }>('mobile-task', 'args:POST /api/ade/tasks/status');
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await page.locator(t('task-status-select')).selectOption(want.statusId);
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/status');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({
    taskId: idOf('Fix login'),
    statusId: want.statusId,
  });
  expect(call?.key).not.toBe('');
});

test('a refused status write puts the select back and a re-pick retries', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ statusId: string }>('mobile-task', 'args:POST /api/ade/tasks/status');
  server.state.failNext.set('/api/ade/tasks/status', {
    status: 409,
    code: 'E_CONFLICT',
    message: 'The task moved on the computer.',
  });
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const select = page.locator(t('task-status-select'));
  const before = await select.inputValue();
  await select.selectOption(want.statusId);
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(1);
  await expect(select).toHaveValue(before);
  await select.selectOption(want.statusId);
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(2);
});

test('Move to Backlog posts the shelf move', async ({ page, server, app }) => {
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(t('task-shelve-backlog'))).toBeVisible();
  await page.locator(t('task-shelve-backlog')).click();
  await expect.poll(() => posts(server, '/api/ade/shelf/move').length).toBe(1);
  expect(JSON.parse(posts(server, '/api/ade/shelf/move')[0]?.body ?? '{}')).toMatchObject({
    taskId: idOf('Fix login'),
    shelf: 'backlog',
    beforeId: '',
  });
});

test('a read-only device sees the hint and no controls', async ({ page, server, app }) => {
  server.state.permissions = { write: false, agentInput: false };
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(t('permission-hint'))).toBeVisible();
  await expect(page.locator(t('task-status-select'))).toHaveCount(0);
  await expect(page.locator(t('task-shelve-backlog'))).toHaveCount(0);
  expect(server.nonGet()).toEqual([]);
});
