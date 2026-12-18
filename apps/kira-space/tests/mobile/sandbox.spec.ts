import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { posts } from './support/taskRoute';

// Frontend half of mobileflow TestPhoneSandboxDenial: the phone shows the owner's sandbox, its
// coverage and a standing denial, and may only acknowledge the denial.

const t = (id: string) => `[data-testid="${id}"]`;
const BOARD = 'http:GET /api/ade/board#denied';
const board = () => contract<{ tasks: { id: string; title: string }[] }>('mobile-sandbox', BOARD);
const taskId = () => board().tasks.find((x) => x.title === 'Fix login')?.id ?? '';

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = board();
});

async function openTask(page: import('@playwright/test').Page, url: string): Promise<void> {
  await page.goto(`${url}task/${encodeURIComponent(taskId())}`);
  await expect(page.locator(t('task-title'))).toHaveText('Fix login');
}

test('contract: the task shows the sandbox chip, its facts and the denial', async ({
  page,
  server,
  app,
}) => {
  await app();
  await openTask(page, server.url);
  const chip = page.locator(t('ade-sandbox-chip')).first();
  await expect(chip).toHaveAttribute('data-access', 'write');
  await expect(chip).toHaveAttribute('data-network', 'allowlist');
  await expect(chip).toHaveAttribute('data-coverage', 'enforced');
  await expect(chip).toHaveAttribute('data-denied', 'true');
  const facts = page.locator(t('task-fact-sandbox'));
  await expect(facts).toContainText('example.com');
  await expect(facts).toContainText('Enforced');
  await expect(facts.locator(t('task-fact-sandbox-exec'))).toContainText('outside the sandbox');
  const need = page.locator(`${t('task-needs')}[data-kind="sandbox blocked"]`);
  await expect(need).toContainText('evil.test:443');
  await expect(page.locator(t('ade-task-launch'))).toHaveCount(0);
});

test('contract: Acknowledge posts the args the flow test sends, once, with a key', async ({
  page,
  server,
  app,
}) => {
  const want = contract<{ taskId: string }>(
    'mobile-sandbox',
    'args:POST /api/ade/tasks/sandbox/ack',
  );
  await app();
  await openTask(page, server.url);
  await page.locator(t('needs-sandbox-ack')).click();
  await expect.poll(() => posts(server, '/api/ade/tasks/sandbox/ack').length).toBe(1);
  const [call] = posts(server, '/api/ade/tasks/sandbox/ack');
  expect(JSON.parse(call?.body ?? '{}')).toEqual(want);
  expect(call?.key).not.toBe('');
});

test('without the write permission there is no Acknowledge', async ({ page, server, app }) => {
  server.state.permissions = { write: false, agentInput: false };
  await app();
  await openTask(page, server.url);
  await expect(page.locator(`${t('task-needs')}[data-kind="sandbox blocked"]`)).toBeVisible();
  await expect(page.locator(t('needs-sandbox-ack'))).toHaveCount(0);
});
