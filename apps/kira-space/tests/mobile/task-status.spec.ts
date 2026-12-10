import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';

// Frontend half of mobileflow TestPhoneTaskStatus: the same status write, from the phone.

const t = (id: string) => `[data-testid="${id}"]`;

// The flow test only orders these tasks, so they sit on Later: open them by route.
const idOf = (title: string): string =>
  contract<{ tasks: { id: string; title: string }[] }>(
    'mobile-task',
    'http:GET /api/ade/board#task-detail',
  ).tasks.find((x) => x.title === title)?.id ?? '';
async function open(
  page: import('@playwright/test').Page,
  server: { url: string },
  title: string,
): Promise<void> {
  await page.goto(`${server.url}task/${encodeURIComponent(idOf(title))}`);
  await expect(page.locator(t('task-title'))).toHaveText(title);
}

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
  await open(page, server, 'Fix login');
  await page.locator(t('task-status-select')).selectOption(want.statusId);
  await expect.poll(() => posts(server, '/api/ade/tasks/status').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/status');
  expect(JSON.parse(call?.body ?? '{}')).toEqual({
    taskId: idOf('Fix login'),
    statusId: want.statusId,
  });
  expect(call?.key).not.toBe('');
});

test('Move to Backlog posts the shelf move', async ({ page, server, app }) => {
  await app();
  await open(page, server, 'Fix login');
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
  await open(page, server, 'Fix login');
  await expect(page.locator(t('permission-hint'))).toBeVisible();
  await expect(page.locator(t('task-status-select'))).toHaveCount(0);
  await expect(page.locator(t('task-shelve-backlog'))).toHaveCount(0);
  expect(server.nonGet()).toEqual([]);
});
