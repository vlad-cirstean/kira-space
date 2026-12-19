import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Locator } from '@playwright/test';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import type { MobileServer } from './support/mockServer';
import { openTaskByRoute } from './support/taskRoute';

// Touch targets and shared empty states on the phone.

const t = (id: string) => `[data-testid="${id}"]`;

const ASK = {
  terminalId: 'term-9ab0',
  event: 'Notification',
  sessionId: 'claude-9ab0',
  cwd: '',
  toolName: '',
  toolUseId: '',
  notificationType: 'permission_prompt',
  message: 'Run the migration?',
  source: '',
  reason: '',
  lastAssistantMessage: '',
  agentId: '',
  background: 0,
};

const waitForQuestion = (server: MobileServer, item: Locator) =>
  expect(async () => {
    server.emit('kira:agent:event', ASK);
    await expect(item).toBeVisible({ timeout: 500 });
  }).toPass();

test('the reply sheet buttons are at least 44px tall', async ({ page, server, app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: true };
  server.state.agentInputGlobal = true;
  server.state.agentSessions = [
    { terminalId: 'term-9ab0', cwd: '~/kira-space-wts/web-app/oauth-login' },
  ];
  await app();
  await page.goto(`${server.url}task/T_auth`);
  const item = page.locator(t('task-needs')).filter({ hasText: 'waiting for your answer' });
  await waitForQuestion(server, item);
  await item.locator(t('needs-reply')).click();
  for (const id of ['reply-close', 'reply-send']) {
    const box = await page.locator(t(id)).boundingBox();
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
  }
});

test('the empty Plan screen renders the shared empty state', async ({ page, server, app }) => {
  server.state.auth = 'ok';
  const board = JSON.parse(
    readFileSync(resolve(__dirname, '../fixtures/ade-v2/board.json'), 'utf8'),
  ) as { tasks: unknown[]; branches: unknown[] };
  server.state.replies.board = { ...board, tasks: [], branches: [] };
  await app();
  await expect(page.locator(`${t('plan-empty')}[data-slot="empty-state"]`)).toBeVisible();
});

test.describe('task surfaces share the desktop look', () => {
  test.beforeEach(async ({ server, app }) => {
    server.state.auth = 'ok';
    server.state.permissions = { write: true, agentInput: false };
    server.state.replies.board = contract('mobile-plan', 'http:GET /api/ade/board#plan-order');
    server.state.replies.planSettings = contract('mobile-plan', 'http:GET /api/ade/plan-settings');
    await app();
  });

  test('a Plan task is the desktop card under the desktop day head', async ({ page }) => {
    await page.locator(t('tab-plan')).click();
    const task = page.locator(t('plan-task')).first();
    await expect(task.locator('[data-slot="card"]')).toBeVisible();
    await expect(
      page.locator(`${t('plan-band-header')} ${t('ade-band-head')}`).first(),
    ).toBeVisible();
    const link = await task.locator(t('plan-task-link')).boundingBox();
    expect(link?.height ?? 0).toBeGreaterThanOrEqual(44);
  });

  test('a Later row is a banded shelf row with the shared status chip', async ({ page }) => {
    await page.locator(t('tab-later')).click();
    const row = page.locator(`${t('later-shelf-later')} ${t('later-item')}`).first();
    await expect(row).toHaveAttribute('data-hue', /.+/);
    await expect(row.locator(t('ade-task-status'))).toBeVisible();
  });

  test('the task header sits on a colour band', async ({ page, server }) => {
    server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
    server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
    await openTaskByRoute(page, server.url, 'Fix login');
    const band = page.locator(t('task-head')).locator('xpath=..');
    expect(await band.evaluate((el) => el.style.getPropertyValue('--band'))).not.toBe('');
  });

  test('a timeline event is a desktop row with a codicon lead', async ({ page, server }) => {
    server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
    server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
    await openTaskByRoute(page, server.url, 'Fix login');
    const toggle = page.locator(t('task-timeline-toggle'));
    if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
    const event = page.locator(t('task-timeline-event')).first();
    await expect(event).toHaveAttribute('data-slot', 'ade-row');
    await expect(event.locator('[data-slot="ade-row-lead"] i.codicon')).toBeVisible();
  });
});
