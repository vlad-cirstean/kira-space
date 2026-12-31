import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute, pairedWithBoard, posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneReviewThreads and adeflow's reply scenario, over contract
// ade-review-threads.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

interface Threads {
  branches: {
    branchId: string;
    unsent: number;
    sendBlocked: string;
    comments: { id: string; state: string; sentAt: number | null }[];
  }[];
}

const threads = () => contract<Threads>('ade-review-threads', 'AdeTaskService.TaskReviewComments');

const thread = (id: string) => `${t('phone-review-thread')}[data-comment-id="${id}"]`;

// `app` first: its reset would drop the state set here.
test.beforeEach(({ server, app: _app }) => {
  pairedWithBoard(server, contract('mobile-task', 'http:GET /api/ade/board#task-detail'));
  server.state.replies.reviewComments = threads();
});

test('the task screen lists threads, resolved ones closed', async ({ page, server, app }) => {
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('phone-review-title'))).toContainText('2');
  await expect(page.locator(t('phone-review-thread'))).toHaveCount(2);
  await expect(page.locator(`${thread('1')} ${t('phone-review-state')}`)).toHaveText('Open');
  await expect(page.locator(`${thread('2')} ${t('phone-review-state')}`)).toHaveText('Answered');
  await expect(page.locator(`${thread('2')} ${t('phone-review-reply')}`)).toContainText(
    'Retries cover a flaky net.',
  );
  await page.locator(t('phone-review-resolved')).click();
  await expect(page.locator(t('phone-review-thread'))).toHaveCount(4);
  await expect(page.locator(`${thread('3')} ${t('phone-review-state')}`)).toHaveText('Resolved');

  // A review push re-reads the threads.
  const next = threads();
  const second = next.branches[0]?.comments[1];
  if (!second) throw new Error('contract has no second comment');
  second.state = 'addressed';
  server.state.replies.reviewComments = next;
  server.emit('kira:adetask:review', { gitRepoId: 'r', branch: 'b' });
  await expect(page.locator(t('phone-review-title'))).toContainText('1');
});

test('resolve, reopen, reply and send each post once with a key', async ({ page, server, app }) => {
  server.state.permissions = { write: true, agentInput: true };
  const branchId = threads().branches[0]?.branchId ?? '';
  await app();
  await openTaskByRoute(page, server.url, FIX);
  const body = async (path: string) => {
    await expect.poll(() => posts(server, path).length).toBe(1);
    const sent = posts(server, path)[0];
    expect(sent?.key).toMatch(/^[0-9a-f-]{36}$/);
    return JSON.parse(sent?.body ?? '{}');
  };

  await page.locator(`${thread('2')} ${t('phone-review-resolve')}`).click();
  expect(await body('/api/ade/review-comments/state')).toEqual({
    branchId,
    id: '2',
    state: 'addressed',
  });

  server.state.requests.length = 0;
  await page.locator(t('phone-review-resolved')).click();
  await page.locator(`${thread('3')} ${t('phone-review-reopen')}`).click();
  expect(await body('/api/ade/review-comments/state')).toEqual({
    branchId,
    id: '3',
    state: 'open',
  });

  await page.locator(`${thread('2')} ${t('phone-review-reply-open')}`).click();
  await page.locator(t('reply-input')).fill('the retry path too');
  await page.locator(t('reply-send')).click();
  await expect(page.locator(t('reply-sheet'))).toHaveCount(0);
  expect(await body('/api/ade/review-comments/reply')).toEqual({
    branchId,
    id: '2',
    text: 'the retry path too',
  });

  const send = page.locator(t('phone-review-send'));
  await expect(send).toHaveText('Send to the orchestrator · 1');
  const sent = threads();
  const branch = sent.branches[0];
  if (!branch) throw new Error('contract has no branch');
  branch.unsent = 0;
  server.state.replies.reviewComments = sent;
  await send.click();
  expect(await body('/api/ade/review-comments/send')).toEqual({ branchId });
  await expect(send).toBeDisabled();
});

test('a blocked branch names why it cannot send', async ({ page, server, app }) => {
  server.state.permissions = { write: true, agentInput: true };
  const blocked = threads();
  const branch = blocked.branches[0];
  if (!branch) throw new Error('contract has no branch');
  branch.sendBlocked = 'only a mine or review branch can be reviewed';
  server.state.replies.reviewComments = blocked;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('phone-review-send'))).toBeDisabled();
  await expect(page.locator(t('phone-review-blocked'))).toHaveText(branch.sendBlocked);
});

test('without permissions the actions give way to hints', async ({ page, server, app }) => {
  server.state.permissions = { write: false, agentInput: false };
  await app();
  await openTaskByRoute(page, server.url, FIX);
  const section = page.locator(t('phone-review'));
  await expect(section.locator(t('permission-hint'))).toHaveCount(2);
  await expect(section.locator(t('phone-review-resolve'))).toHaveCount(0);
  await expect(section.locator(t('phone-review-send'))).toHaveCount(0);
});

test('a task without comments has no review section', async ({ page, server, app }) => {
  server.state.replies.reviewComments = { branches: [] };
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('task-activity'))).toBeVisible();
  await expect(page.locator(t('phone-review'))).toHaveCount(0);
});
