// Contract ade-last-said, backend half: adeflow TestSessionLastSaid.
import { expect, test } from './fixtures';
import {
  adeFixture,
  emitSessions,
  FIXED_NOW,
  openPlan,
  openSessions,
  selectTask,
} from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// The agent's newest reply shows under its session on the task's Main tab, the Sessions tab and
// the plan card, clamped to two lines.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_bill';
const SESSION = 'tk01';

interface WireSession extends Record<string, unknown> {
  id: string;
  taskId: string;
}

type Key = 'first' | 'subagent' | 'replaced' | 'long';

/** The fixture sessions with the contract's stored message on `tk01`. */
function sessionsAt(key?: Key, extra = 0): { sessions: WireSession[] } {
  const base = adeFixture<{ sessions: WireSession[] }>('sessions').sessions;
  const said = key
    ? contract<{ sessions: WireSession[] }>('ade-last-said', `AdeTaskService.Sessions#${key}`)
        .sessions[0]
    : undefined;
  const sessions = base.map((s) =>
    s.id === SESSION && said
      ? {
          ...s,
          lastMessage: said.lastMessage,
          lastMessageSub: said.lastMessageSub,
          lastMessageAt: FIXED_NOW - 60_000,
        }
      : s,
  );
  const src = base.find((s) => s.id === 'b1c2');
  for (let i = 0; i < extra && src; i++) sessions.push({ ...src, id: `ex${i}`, taskId: TASK });
  return { sessions };
}

const text = (key: Key): string => {
  const said = contract<{ sessions: { lastMessage: string }[] }>(
    'ade-last-said',
    `AdeTaskService.Sessions#${key}`,
  ).sessions[0];
  if (!said) throw new Error('contract has no session');
  return said.lastMessage;
};

const main = (page: import('@playwright/test').Page, id = SESSION) =>
  page.locator(`${t('ade-main-session')}[data-session-id="${id}"]`);

test('contract: the Main tab shows the stored reply under its session and follows each Stop', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await selectTask(page, TASK);
  const said = main(page).locator(t('ade-main-last-said'));
  await expect(said).toContainText('Last said');
  await expect(said).toContainText(text('first').split('\n')[0] ?? '');
  await expect(said).not.toHaveAttribute('data-sub', /.+/);

  control.respond(IPC.adeTaskSessions, sessionsAt('subagent'));
  await emitSessions(page);
  await expect(said).toContainText('Last said (subagent)');
  await expect(said).toContainText(text('subagent'));
  await expect(said).toHaveAttribute('data-sub', 'true');

  control.respond(IPC.adeTaskSessions, sessionsAt('replaced'));
  await emitSessions(page);
  await expect(said).toContainText(text('replaced'));
  await expect(said).not.toHaveAttribute('data-sub', /.+/);
});

test('contract: the reply is phrasing content with an ellipsis, named apart from the tab button', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('long') },
  ]);
  await selectTask(page, TASK);
  const said = main(page).locator(t('ade-main-last-said'));
  await expect(said).toContainText('…');
  expect(await said.evaluate((el) => el.tagName)).toBe('SPAN');
  // Inside the button: no block element, and the reply stays out of its accessible name.
  const button = main(page).locator('button');
  expect(await button.locator('p').count()).toBe(0);
  expect(await button.getAttribute('aria-label')).not.toContain('word');
  const describedBy = (await button.getAttribute('aria-describedby')) ?? '';
  await expect(page.locator(`#${describedBy}`)).toContainText('word');
});

test('a running session with no reply says so, a stopped one shows no block', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await selectTask(page, TASK);
  await expect(main(page, 'b1c2').locator(t('ade-main-last-said'))).toHaveText('No reply yet');
  await expect(main(page, 'rv01')).toBeVisible();
  await expect(main(page, 'rv01').locator(t('ade-main-last-said'))).toHaveCount(0);
});

test('contract: the card shows the newest reply, a task without one none', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('replaced') },
  ]);
  const card = (id: string) => page.locator(`${t('ade-card')}[data-task-id="${id}"]`);
  await expect(card(TASK).locator(t('ade-card-last-said'))).toContainText(text('replaced'));
  await expect(card('T_auth')).toBeVisible();
  await expect(card('T_auth').locator(t('ade-card-last-said'))).toHaveCount(0);
});

test('the reply clamps to two lines', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await selectTask(page, TASK);
  const clamp = await main(page)
    .locator(t('ade-main-last-said'))
    .evaluate((el) => getComputedStyle(el).getPropertyValue('-webkit-line-clamp'));
  expect(clamp).toBe('2');
});

test('contract: the Sessions tab row shows the reply', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('replaced') },
  ]);
  await openSessions(page, TASK);
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const row = page.locator(
    `${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}[data-session-id="${SESSION}"]`,
  );
  await expect(row.locator(t('ade-session-last-said'))).toContainText(text('replaced'));
});

test('past five sessions the Main tab lists five and a button opens the Sessions tab', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first', 2) },
  ]);
  await selectTask(page, TASK);
  await expect(page.locator(t('ade-main-session'))).toHaveCount(5);
  await page.locator(t('ade-main-sessions-all')).click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
});

test('clicking a Main tab session opens it in the Sessions tab', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await selectTask(page, TASK);
  await main(page).locator('button').click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(t(`ade-session-tab-${SESSION}`))).toHaveAttribute(
    'data-selected',
    'true',
  );
});
