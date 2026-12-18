import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { idOf, openTaskByRoute, posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneTaskStatus: the same status write, from the phone.

const t = (id: string) => `[data-testid="${id}"]`;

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
  const want = contract<{ status: string; waitingOn: string }>(
    'mobile-task',
    'args:POST /api/ade/tasks/status',
  );
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await page.locator(t('task-status-input')).fill(want.status);
  await page.locator(t('task-waiting-on-input')).fill(want.waitingOn);
  await page.locator(t('task-status-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/status');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({
    taskId: idOf('Fix login'),
    status: want.status,
    waitingOn: want.waitingOn,
  });
  expect(call?.key).not.toBe('');
});

test('a refused status write keeps the text and a second save retries', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ status: string }>('mobile-task', 'args:POST /api/ade/tasks/status');
  server.state.failNext.set('/api/ade/tasks/status', {
    status: 409,
    code: 'E_CONFLICT',
    message: 'The task moved on the computer.',
  });
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const input = page.locator(t('task-status-input'));
  await input.fill(want.status);
  await page.locator(t('task-status-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(1);
  await expect(input).toHaveValue(want.status);
  await page.locator(t('task-status-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(2);
});

test('contract: Mark done posts the args the flow test sends, once, with a key', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ done: boolean }>('mobile-task', 'args:POST /api/ade/tasks/done');
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(t('task-done'))).toHaveText('Mark done');
  await page.locator(t('task-done')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/done').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/done');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({ taskId: idOf('Fix login'), done: want.done });
  expect(call?.key).not.toBe('');
});

test('a done task offers Reopen', async ({ page, server, app }) => {
  const board = contract<{ tasks: { title: string; done: boolean }[] }>(
    'mobile-task',
    'http:GET /api/ade/board#task-detail',
  );
  for (const task of board.tasks) if (task.title === 'Fix login') task.done = true;
  server.state.replies.board = board;
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(t('task-done'))).toHaveText('Reopen');
  await page.locator(t('task-done')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/done').length).toBe(1);
  expect(JSON.parse(posts(server, '/api/ade/tasks/done')[0]?.body ?? '{}')).toMatchObject({
    done: false,
  });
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
  await expect(page.locator(t('task-status-input'))).toHaveCount(0);
  await expect(page.locator(t('task-shelve-backlog'))).toHaveCount(0);
  await expect(page.locator(t('task-done'))).toHaveCount(0);
  expect(server.nonGet()).toEqual([]);
});

test('contract: a session line shows the status its step agent set', async ({
  page,
  server,
  app,
}) => {
  const own = contract<{ status: string; waitingOn: string }>(
    'ade-task-status',
    'AdeTaskService.Sessions#stepStatus',
  );
  const sessions = structuredClone(
    contract<{ sessions: { taskId: string }[] }>(
      'mobile-task',
      'http:GET /api/ade/sessions#task-detail',
    ),
  );
  for (const s of sessions.sessions) {
    if (s.taskId === idOf('Fix login'))
      Object.assign(s, { status: own.status, waitingOn: own.waitingOn });
  }
  server.state.replies.sessions = sessions;
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const line = page.locator(t('plan-session-status')).first();
  await expect(line).toContainText(own.status);
  await expect(line).toContainText(own.waitingOn);
});
