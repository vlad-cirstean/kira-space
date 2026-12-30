import { expect, style, test, type UiLocator, type UiPage } from './fixtures';
import {
  emitSessions,
  openPlan,
  openSessions,
  selectTask,
  sessionsWithReply,
} from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// The last-said box, a label over two lines of reply, keeps its height for short, long and empty
// text, so no row resizes when the reply changes.

const TASK = 'T_bill';
const SESSION = 'tk01';
const LONG = 'word '.repeat(60);
// Past two lines even in the wide Main tab.
const LONGER = 'word '.repeat(300);
const LINES = 'a\nb\nc\nd\ne';

const height = async (el: UiLocator) => (await el.boundingBox())?.height ?? Number.NaN;
const lineHeight = async (el: UiLocator) => Number.parseFloat(await style(el, 'line-height'));

const main = (page: UiPage, id = SESSION) =>
  page
    .locator(`${t('ade-main-session')}[data-session-id="${id}"]`)
    .locator(t('ade-main-last-said'));

test('the Main tab box is three lines for short, long, empty and placeholder text', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithReply('ok') },
  ]);
  await selectTask(page, TASK);
  const short = await height(main(page));
  expect(short).toBeCloseTo((await lineHeight(main(page))) * 3, 0);
  for (const message of [LONG, LINES, undefined]) {
    control.respond(IPC.adeTaskSessions, sessionsWithReply(message));
    await emitSessions(page);
    const next = await height(main(page));
    expect(Math.abs(next - short)).toBeLessThan(0.5);
  }
  // Cut with an ellipsis, not clipped under the fixed height.
  control.respond(IPC.adeTaskSessions, sessionsWithReply(LONGER));
  await emitSessions(page);
  await expect
    .poll(() => style(main(page).locator(t('ade-main-last-said-text')), 'text-overflow'))
    .toBe('ellipsis');
  const waiting = main(page, 'b1c2');
  await expect(waiting).toHaveText('No reply yet');
  expect(Math.abs((await height(waiting)) - short)).toBeLessThan(0.5);
  const stopped = main(page, 'rv01');
  await expect(stopped).toHaveAttribute('data-empty', 'true');
  expect(Math.abs((await height(stopped)) - short)).toBeLessThan(0.5);
});

test('the Sessions row keeps its height as the reply changes', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithReply('ok') },
  ]);
  await openSessions(page, TASK);
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const row = page.locator(
    `${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}[data-session-id="${SESSION}"]`,
  );
  const said = row.locator(t('ade-session-last-said'));
  const rowH = async () => (await row.boundingBox())?.height ?? 0;
  const baseSaid = await height(said);
  const baseRow = await rowH();
  for (const message of [LONG, LINES, undefined]) {
    control.respond(IPC.adeTaskSessions, sessionsWithReply(message));
    await emitSessions(page);
    expect(Math.abs((await height(said)) - baseSaid)).toBeLessThan(0.5);
    expect(Math.abs((await rowH()) - baseRow)).toBeLessThan(0.5);
  }
});

test('the plan card clamps the reply at two lines and keeps its height', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithReply('ok') },
  ]);
  const card = page.locator(`${t('ade-card')}[data-task-id="${TASK}"]`);
  const said = card.locator(t('ade-card-last-said'));
  const short = await height(said);
  // Three lines for a one-line reply, with no padding under the clamp for a fourth to peek into.
  expect(short).toBeCloseTo((await lineHeight(said)) * 3, 0);
  const cardH = (await card.boundingBox())?.height ?? 0;
  control.respond(IPC.adeTaskSessions, sessionsWithReply(LONG));
  await emitSessions(page);
  const long = await height(said);
  expect(Math.abs(long - short)).toBeLessThan(0.5);
  expect(Math.abs(((await card.boundingBox())?.height ?? 0) - cardH)).toBeLessThan(0.5);
  control.respond(IPC.adeTaskSessions, sessionsWithReply(LINES));
  await emitSessions(page);
  expect(Math.abs((await height(said)) - short)).toBeLessThan(0.5);
  expect(Math.abs(((await card.boundingBox())?.height ?? 0) - cardH)).toBeLessThan(0.5);
  control.respond(IPC.adeTaskSessions, sessionsWithReply(LONG));
  await emitSessions(page);
  const reply = card.locator(t('ade-card-last-said-text'));
  expect(await style(reply, 'text-overflow')).toBe('ellipsis');
  expect(await style(reply, '-webkit-line-clamp')).toBe('2');
});
