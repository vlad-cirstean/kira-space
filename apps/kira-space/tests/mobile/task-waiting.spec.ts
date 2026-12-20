import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { idOf, openTaskByRoute, posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneTaskWaiting: the same waiting-on write, from the phone.

const t = (id: string) => `[data-testid="${id}"]`;

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
});

test('contract: a waiting-on save posts the args the flow test sends, once, with a key', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ waitingOn: string }>('mobile-task', 'args:POST /api/ade/tasks/waiting');
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await page.locator(t('task-waiting-on-input')).fill(want.waitingOn);
  await page.locator(t('task-waiting-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/waiting').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/waiting');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({
    taskId: idOf('Fix login'),
    waitingOn: want.waitingOn,
  });
  expect(call?.key).not.toBe('');
});

test('a refused waiting-on write keeps the text and a second save retries', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ waitingOn: string }>('mobile-task', 'args:POST /api/ade/tasks/waiting');
  server.state.failNext.set('/api/ade/tasks/waiting', {
    status: 409,
    code: 'E_CONFLICT',
    message: 'The task moved on the computer.',
  });
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const input = page.locator(t('task-waiting-on-input'));
  await input.fill(want.waitingOn);
  await page.locator(t('task-waiting-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/waiting').length).toBe(1);
  await expect(input).toHaveValue(want.waitingOn);
  await page.locator(t('task-waiting-save')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/waiting').length).toBe(2);
});

test('contract: the step leads the chips and the facts list the step and the wait', async ({
  page,
  server,
  app,
}) => {
  const line = contract<{ step: string; waitingOn: string }>(
    'ade-task-step',
    'AdeTaskService.UpdateTask#waiting',
  );
  const board = structuredClone(
    contract<{ tasks: { title: string; step: string; waitingOn: string }[] }>(
      'mobile-task',
      'http:GET /api/ade/board#task-detail',
    ),
  );
  for (const task of board.tasks) {
    if (task.title === 'Fix login')
      Object.assign(task, { step: line.step, waitingOn: line.waitingOn });
  }
  server.state.replies.board = board;
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(`${t('task-head')} ${t('ade-task-step')}`)).toHaveText(line.step);
  await expect(page.locator(t('task-fact-step'))).toContainText(line.step);
  await expect(page.locator(t('task-fact-waiting-on'))).toContainText(line.waitingOn);
  await expect(page.locator(t('task-waiting-on-input'))).toHaveCount(1);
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
  await expect(page.locator(t('task-waiting-on-input'))).toHaveCount(0);
  await expect(page.locator(t('task-shelve-backlog'))).toHaveCount(0);
  await expect(page.locator(t('task-done'))).toHaveCount(0);
  expect(server.nonGet()).toEqual([]);
});

test('contract: a session line shows what its step agent waits on', async ({
  page,
  server,
  app,
}) => {
  const own = contract<{ waitingOn: string }>(
    'ade-task-step',
    'AdeTaskService.Sessions#stepWaiting',
  );
  const sessions = structuredClone(
    contract<{ sessions: { taskId: string }[] }>(
      'mobile-task',
      'http:GET /api/ade/sessions#task-detail',
    ),
  );
  for (const s of sessions.sessions) {
    if (s.taskId === idOf('Fix login')) Object.assign(s, { waitingOn: own.waitingOn });
  }
  server.state.replies.sessions = sessions;
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  await expect(page.locator(t('plan-session-status')).first()).toContainText(own.waitingOn);
});
