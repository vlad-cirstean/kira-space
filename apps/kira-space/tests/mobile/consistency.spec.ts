import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Locator } from '@playwright/test';
import { contract } from '../ui/support/contract';
import { keyGeometry } from '../ui/support/taskKey';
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

/** The session row whose agent asks. */
const asking = (page: Page) => page.locator(`${t('plan-session')}[data-kind="input"]`);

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
  const item = asking(page);
  await waitForQuestion(server, item);
  await item.locator(t('plan-reply')).click();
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

test('Plan and Later rows are the desktop card, day head and banded shelf row', async ({
  page,
  server,
  app,
}) => {
  server.state.auth = 'ok';
  server.state.replies.board = contract('mobile-plan', 'http:GET /api/ade/board#plan-order');
  server.state.replies.planSettings = contract('mobile-plan', 'http:GET /api/ade/plan-settings');
  await app();
  const task = page.locator(t('plan-task')).first();
  await expect(task.locator('[data-slot="card"]')).toBeVisible();
  await expect(
    page.locator(`${t('plan-band-header')} ${t('ade-band-head')}`).first(),
  ).toBeVisible();
  const link = await task.locator(t('plan-task-link')).boundingBox();
  expect(link?.height ?? 0).toBeGreaterThanOrEqual(44);
  await page.locator(t('tab-later')).click();
  const row = page.locator(`${t('later-shelf-later')} ${t('later-item')}`).first();
  await expect(row).toHaveAttribute('data-hue', /.+/);
  await expect(row.locator(t('ade-status-cell'))).toHaveCount(1);
});

test('the task header sits on a colour band and events are desktop rows', async ({
  page,
  server,
  app,
}) => {
  server.state.auth = 'ok';
  server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
  server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const band = page.locator(t('task-head')).locator('xpath=..');
  expect(await band.evaluate((el) => el.style.getPropertyValue('--band'))).not.toBe('');
  const toggle = page.locator(t('task-timeline-toggle'));
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
  const event = page.locator(t('task-timeline-event')).first();
  await expect(event).toHaveAttribute('data-slot', 'ade-row');
  await expect(event.locator('[data-slot="ade-row-lead"] i.codicon')).toBeVisible();
});

test('the Jira key sits at the right of the title line on Plan, Later and the task head', async ({
  page,
  server,
  app,
}) => {
  const long =
    'A very long task title that wraps onto several lines on a narrow phone screen for sure';
  const board = structuredClone(
    contract<{ tasks: { title: string; jira: unknown }[] }>(
      'mobile-plan',
      'http:GET /api/ade/board#plan-order',
    ),
  );
  const jira = (key: string) => ({
    key,
    url: `https://acme.atlassian.net/browse/${key}`,
    face: { host: 'acme.atlassian.net', hostKind: 'web', mono: true, primary: key, secondary: '' },
  });
  const set = (title: string, patch: Record<string, unknown>) =>
    Object.assign(board.tasks.find((x) => x.title === title) ?? {}, patch);
  set('Ship login', { title: long, jira: jira('PROJECTNAME-12345') });
  set('Fix cart', { jira: jira('WEB-1') });
  set('Write docs', { jira: jira('Write docs') });
  set('Triage', { title: long, jira: jira('PROJECTNAME-12345') });
  set('Someday', { jira: jira('WEB-2') });
  server.state.auth = 'ok';
  server.state.replies.board = board;
  server.state.replies.planSettings = contract('mobile-plan', 'http:GET /api/ade/plan-settings');
  await app();

  const card = (title: string) =>
    page
      .locator(t('plan-task'))
      .filter({ has: page.locator(t('plan-task-title'), { hasText: title }) });
  const geos = [];
  for (const title of [long, 'Fix cart']) {
    const g = await keyGeometry(card(title), t('plan-task-title'), t('plan-jira'));
    const link = await card(title).locator(t('plan-task-link')).boundingBox();
    expect(g.key).not.toBeNull();
    expect(g.keyAfterTitle).toBe(true);
    expect(g.title.right).toBeLessThanOrEqual((g.key?.x ?? 0) + 1);
    // On the title's first line, left of the chevron.
    expect(g.key?.y ?? 0).toBeLessThan(g.title.y + 24);
    expect(g.key?.right ?? 0).toBeLessThan((link?.x ?? 0) + (link?.width ?? 0) - 8);
    geos.push(g);
  }
  expect(Math.abs((geos[0]?.key?.right ?? 0) - (geos[1]?.key?.right ?? 0))).toBeLessThanOrEqual(1);
  await expect(card('Write docs').locator(t('plan-jira'))).toHaveCount(0);

  await page.locator(t('tab-later')).click();
  const rows = page.locator(t('later-item'));
  const later = [];
  for (const title of [long, 'Someday']) {
    const r = rows.filter({ hasText: title });
    later.push(await keyGeometry(r, t('later-link'), t('later-jira')));
    await expect(r).not.toContainText('PROJECTNAME-12345 ·');
  }
  for (const g of later) {
    expect(g.key).not.toBeNull();
    expect(g.keyAfterTitle).toBe(true);
  }
  expect(Math.abs((later[0]?.key?.right ?? 0) - (later[1]?.key?.right ?? 0))).toBeLessThanOrEqual(
    1,
  );
});

test('the task detail head shows the Jira key right of the title', async ({
  page,
  server,
  app,
}) => {
  const board = structuredClone(
    contract<{ tasks: { title: string; jira: unknown }[] }>(
      'mobile-task',
      'http:GET /api/ade/board#task-detail',
    ),
  );
  const keyed = board.tasks.find((x) => x.title === 'Fix login');
  if (!keyed) throw new Error('contract has no Fix login');
  keyed.jira = {
    key: 'WEB-311',
    url: 'https://acme.atlassian.net/browse/WEB-311',
    face: {
      host: 'acme.atlassian.net',
      hostKind: 'web',
      mono: true,
      primary: 'WEB-311',
      secondary: '',
    },
  };
  server.state.auth = 'ok';
  server.state.replies.board = board;
  server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
  await app();
  await openTaskByRoute(page, server.url, 'Fix login');
  const title = await page.locator(t('task-title')).boundingBox();
  const key = page.locator(t('task-issue'));
  await expect(key).toHaveText('WEB-311');
  const box = await key.boundingBox();
  expect(box?.x ?? 0).toBeGreaterThanOrEqual((title?.x ?? 0) + (title?.width ?? 0) - 1);
});
