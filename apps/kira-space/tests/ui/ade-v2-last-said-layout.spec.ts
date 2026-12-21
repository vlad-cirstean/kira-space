import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { adeFixture, emitSessions, openPlan, openSessions, selectTask } from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// The last-said box is two lines tall for short, long and empty text, so no row resizes when the
// reply changes.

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

const box = (el: Locator) =>
  el.evaluate((node) => {
    const style = getComputedStyle(node);
    return {
      height: node.getBoundingClientRect().height,
      lineHeight: Number.parseFloat(style.lineHeight),
      clamp: style.getPropertyValue('-webkit-line-clamp'),
      paddingBottom: style.paddingBottom,
    };
  });

const main = (page: Page, id = SESSION) =>
  page
    .locator(`${t('ade-main-session')}[data-session-id="${id}"]`)
    .locator(t('ade-main-last-said'));

test('the Main tab box is two lines for short, long, empty and placeholder text', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWith('ok') },
  ]);
  await selectTask(page, TASK);
  const short = await box(main(page));
  expect(short.height).toBeCloseTo(short.lineHeight * 2, 0);
  for (const message of [LONG, undefined]) {
    control.respond(IPC.adeTaskSessions, sessionsWith(message));
    await emitSessions(page);
    const next = await box(main(page));
    expect(Math.abs(next.height - short.height)).toBeLessThan(0.5);
  }
  const waiting = main(page, 'b1c2');
  await expect(waiting).toHaveText('No reply yet');
  expect(Math.abs((await box(waiting)).height - short.height)).toBeLessThan(0.5);
  const stopped = main(page, 'rv01');
  await expect(stopped).toHaveAttribute('data-empty', 'true');
  expect(Math.abs((await box(stopped)).height - short.height)).toBeLessThan(0.5);
});

test('the Sessions row keeps its height as the reply changes', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWith('ok') },
  ]);
  await openSessions(page, TASK);
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const row = page.locator(
    `${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}[data-session-id="${SESSION}"]`,
  );
  const said = row.locator(t('ade-session-last-said'));
  const rowH = async () => (await row.boundingBox())?.height ?? 0;
  const baseSaid = (await box(said)).height;
  const baseRow = await rowH();
  for (const message of [LONG, undefined]) {
    control.respond(IPC.adeTaskSessions, sessionsWith(message));
    await emitSessions(page);
    expect(Math.abs((await box(said)).height - baseSaid)).toBeLessThan(0.5);
    expect(Math.abs((await rowH()) - baseRow)).toBeLessThan(0.5);
  }
});

test('the plan card clamps at two lines and keeps its height', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWith('ok') },
  ]);
  const card = page.locator(`${t('ade-card')}[data-task-id="${TASK}"]`);
  const said = card.locator(t('ade-card-last-said'));
  const short = await box(said);
  const cardH = (await card.boundingBox())?.height ?? 0;
  control.respond(IPC.adeTaskSessions, sessionsWith(LONG));
  await emitSessions(page);
  const long = await box(said);
  expect(Math.abs(long.height - short.height)).toBeLessThan(0.5);
  expect(Math.abs(((await card.boundingBox())?.height ?? 0) - cardH)).toBeLessThan(0.5);
  expect(long.clamp).toBe('2');
  expect(long.paddingBottom).toBe('0px');
});
