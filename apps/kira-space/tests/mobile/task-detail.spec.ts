import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openPlanCard } from './support/planCard';

// Frontend half of mobileflow TestPhoneTaskDetail: the task screen shows what the flow test built.

const t = (id: string) => `[data-testid="${id}"]`;
const board = () => contract('mobile-task', 'http:GET /api/ade/board#task-detail');
const FIX = 'Fix login';
const BROKEN = 'Broken check';

// The flow test only orders these tasks, so they sit on Later: open them by route.
const idOf = (title: string): string =>
  contract<{ tasks: { id: string; title: string }[] }>(
    'mobile-task',
    'http:GET /api/ade/board#task-detail',
  ).tasks.find((x) => x.title === title)?.id ?? '';
async function openTask(
  page: import('@playwright/test').Page,
  server: { url: string },
  title: string,
): Promise<void> {
  await page.goto(`${server.url}task/${encodeURIComponent(idOf(title))}`);
  await expect(page.locator(t('task-title'))).toHaveText(title);
}

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = board();
  server.state.replies.sessions = contract('mobile-task', 'http:GET /api/ade/sessions#task-detail');
  server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
});

test('contract: the task shows its steps, the handover and the notes', async ({
  page,
  server,
  app,
}) => {
  await app();
  await openTask(page, server, FIX);
  await expect(page.locator(t('task-step'))).toHaveCount(2);
  await expect(page.locator(t('task-handover-body'))).toHaveText('start with the cart total');
  await expect(page.locator(t('task-notes'))).toHaveText('No notes');
});

test('contract: a task with a failed script step shows the notes and the step command', async ({
  page,
  server,
  app,
}) => {
  await app();
  await openTask(page, server, BROKEN);
  await expect(page.locator(t('task-notes'))).toHaveText('check the cache layer');
  await expect(page.locator(t('task-step')).first()).toContainText('echo oops >&2; exit 2');
});

test('a run line shows its note and opens its log on demand', async ({ page, server, app }) => {
  server.state.replies.board = undefined;
  server.state.replies.sessions = undefined;
  server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
  await app();
  await openPlanCard(page);
  const line = page.locator(t('task-run-line')).first();
  await expect(line).toBeVisible();
  await line.locator(t('task-run-log-toggle')).click();
  await expect(page.locator(t('plan-steps'))).toContainText('oops');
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
    await openTask(page, server, FIX);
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
