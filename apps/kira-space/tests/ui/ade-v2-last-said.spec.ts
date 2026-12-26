// Contract ade-last-said, backend half: adeflow TestSessionLastSaid.

import { expect, style, test } from './fixtures';
import {
  adeFixture,
  emitSessions,
  FIXED_NOW,
  lastSaidText,
  openPlan,
  openSessions,
  selectTask,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { expectDescribes } from './support/twoDrivers';

// The agent's newest reply shows under its session on the task's Main tab, the Sessions tab and
// the plan card, clamped to two lines.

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
          lastMessageAt: FIXED_NOW - 60_000,
        }
      : s,
  );
  const src = base.find((s) => s.id === 'b1c2');
  for (let i = 0; i < extra && src; i++) sessions.push({ ...src, id: `ex${i}`, taskId: TASK });
  return { sessions };
}

const text = lastSaidText;

const main = (page: import('@workbench/testing/ui/driver/api').UiPage, id = SESSION) =>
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

  control.respond(IPC.adeTaskSessions, sessionsAt('subagent'));
  await emitSessions(page);
  await expect(said).toContainText(text('first').split('\n')[0] ?? '');

  control.respond(IPC.adeTaskSessions, sessionsAt('replaced'));
  await emitSessions(page);
  await expect(said).toContainText(text('replaced'));
});

test('contract: a long reply ends with an ellipsis and holds no block element', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('long') },
  ]);
  await selectTask(page, TASK);
  const said = main(page).locator(t('ade-main-last-said'));
  await expect(said).toContainText('…');
  const button = main(page).getByRole('button');
  expect(await button.getByRole('paragraph', { includeHidden: true }).count()).toBe(0);
});

test('the reply is phrasing content, named apart from the tab button', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('long') },
  ]);
  await selectTask(page, TASK);
  const said = main(page).locator(t('ade-main-last-said'));
  await expect(said).toContainText('word');
  // Inside the button: the reply stays out of its accessible name.
  const button = main(page).getByRole('button');
  expect(await button.getAttribute('aria-label')).not.toContain('word');
  // A browser also names the element kind and the description; GPUI has neither.
  await expectDescribes(button, said, 'word');
});

test('a running session with no reply says so, a stopped one shows an empty block', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await selectTask(page, TASK);
  await expect(main(page, 'b1c2').locator(t('ade-main-last-said'))).toHaveText('No reply yet');
  await expect(main(page, 'rv01')).toBeVisible();
  const stopped = main(page, 'rv01').locator(t('ade-main-last-said'));
  await expect(stopped).toHaveAttribute('data-empty', 'true');
  await expect(stopped).toHaveText('');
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
  const clamp = await style(main(page).locator(t('ade-main-last-said')), '-webkit-line-clamp');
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
  await main(page).getByRole('button').click();
  await expect(page.locator(t('ade-sessions-tab'))).toBeVisible();
  await expect(page.locator(t(`ade-session-tab-${SESSION}`))).toHaveAttribute(
    'data-selected',
    'true',
  );
});
