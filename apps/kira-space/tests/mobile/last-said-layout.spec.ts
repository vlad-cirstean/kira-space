import type { Locator } from '@playwright/test';
import { adeFixture } from '../ui/support/adeV2';
import { expect, test } from './fixtures';

// Phone half of the two-line last-said box: short, long and empty text take the same height.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_bill';
const SESSION = 'tk01';
const LONG = 'word '.repeat(60);

interface WireSession extends Record<string, unknown> {
  id: string;
}

const sessionsWith = (message?: string) => ({
  sessions: adeFixture<{ sessions: WireSession[] }>('sessions').sessions.map((s) =>
    s.id === SESSION && message ? { ...s, lastMessage: message, lastMessageAt: 1 } : s,
  ),
});

const height = (el: Locator) => el.evaluate((n) => n.getBoundingClientRect().height);
const lineHeight = (el: Locator) =>
  el.evaluate((n) => Number.parseFloat(getComputedStyle(n).lineHeight));

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
});

test('the plan card box is two lines and the card keeps its height', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.sessions = sessionsWith('ok');
  await app();
  await page.locator(t('tab-plan')).click();
  const card = page.locator(`${t('plan-task')}[data-task-id="${TASK}"]`);
  const said = card.locator(t('plan-last-said'));
  await expect(said).toBeVisible();
  const short = await height(said);
  expect(Math.abs(short - 2 * (await lineHeight(said)))).toBeLessThan(1);
  const cardH = await height(card);
  server.state.replies.sessions = sessionsWith(LONG);
  server.emit('kira:adetask:sessions', null);
  await expect(said).toContainText('word');
  expect(Math.abs((await height(said)) - short)).toBeLessThan(0.5);
  expect(Math.abs((await height(card)) - cardH)).toBeLessThan(0.5);
});

test('the task screen box is two lines for short, long, empty and placeholder text', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.sessions = sessionsWith('ok');
  await app();
  await page.goto(`${server.url}task/${TASK}`);
  await expect(page.locator(t('plan-session-list'))).toBeVisible();
  const rows = page.locator(t('plan-session'));
  const said = rows.locator(t('plan-session-last-said'));
  const short = await height(said.filter({ hasText: 'ok' }).first());
  expect(Math.abs(short - 2 * (await lineHeight(said.first())))).toBeLessThan(1);
  const heights = async () =>
    said.evaluateAll((ns) => ns.map((n) => n.getBoundingClientRect().height));
  for (const message of [LONG, undefined]) {
    server.state.replies.sessions = sessionsWith(message);
    server.emit('kira:adetask:sessions', null);
    await expect(said.filter({ hasText: 'No reply yet' })).not.toHaveCount(0);
    for (const h of await heights()) expect(Math.abs(h - short)).toBeLessThan(0.5);
  }
  await expect(said.and(page.locator('[data-empty]'))).not.toHaveCount(0);
});
