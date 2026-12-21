import { adeFixture, lastSaidText as stored } from '../ui/support/adeV2';
import { expect, test } from './fixtures';

// Frontend half of adeflow TestSessionLastSaid (contract ade-last-said): the phone shows the
// stored reply on a plan card and under each session of the task screen.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_bill';
const SESSION = 'tk01';
const NOW = 1_790_070_000_000;

interface WireSession extends Record<string, unknown> {
  id: string;
}

/** The fixture sessions with the stored message on `tk01`, or none. */
const sessionsWith = (message?: string) => ({
  sessions: adeFixture<{ sessions: WireSession[] }>('sessions').sessions.map((s) =>
    s.id === SESSION && message ? { ...s, lastMessage: message, lastMessageAt: NOW - 60_000 } : s,
  ),
});

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
});

test('contract: the plan card shows the reply and an SSE signal brings the next one', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.sessions = sessionsWith(stored('first'));
  await app();
  await page.locator(t('tab-plan')).click();
  const said = page.locator(`${t('plan-task')}[data-task-id="${TASK}"] ${t('plan-last-said')}`);
  await expect(said).toContainText(stored('first').split('\n')[0] ?? '');

  server.state.replies.sessions = sessionsWith(stored('replaced'));
  server.emit('kira:adetask:sessions', null);
  await expect(said).toContainText(stored('replaced'));
  await expect(
    page.locator(`${t('plan-task')}[data-task-id="T_auth"] ${t('plan-last-said')}`),
  ).toHaveCount(0);
});

test('contract: the task screen shows the reply per session, a running one without says so', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.sessions = sessionsWith(stored('replaced'));
  await app();
  await page.goto(`${server.url}task/${TASK}`);
  await expect(page.locator(t('plan-session-list'))).toBeVisible();
  const rows = page.locator(t('plan-session'));
  const said = rows.locator(t('plan-session-last-said'));
  await expect(said.filter({ hasText: stored('replaced') })).toHaveCount(1);
  await expect(said.filter({ hasText: 'No reply yet' })).not.toHaveCount(0);
});

test("contract: a subagent stop leaves the phone on the agent's own reply", async ({
  page,
  server,
  app,
}) => {
  expect(stored('subagent')).toBe(stored('first'));
  server.state.replies.sessions = sessionsWith(stored('subagent'));
  await app();
  await page.locator(t('tab-plan')).click();
  const card = page.locator(`${t('plan-task')}[data-task-id="${TASK}"] ${t('plan-last-said')}`);
  await expect(card).toContainText(stored('first').split('\n')[0] ?? '');
  await expect(card).not.toContainText('(subagent)');

  await page.goto(`${server.url}task/${TASK}`);
  await expect(page.locator(t('plan-session-list'))).toBeVisible();
  const said = page.locator(t('plan-session-last-said')).filter({ hasText: stored('subagent') });
  await expect(said).toHaveCount(1);
  await expect(said).not.toContainText('(subagent)');
});
