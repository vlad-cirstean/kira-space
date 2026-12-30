import { expect, style, test, type UiLocator, type UiPage } from './fixtures';
import { emitSessions, openPlan, openSessions, sessionsWithReply } from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// The last-said box, a label over two lines of reply, keeps its height for short and long text, so
// no row resizes when the reply changes. A row still waiting for its first reply takes one line.

const TASK = 'T_bill';
const SESSION = 'tk01';
const LONG = 'word '.repeat(60);
// Past two lines even in the menu row.
const LONGER = 'word '.repeat(300);
const LINES = 'a\nb\nc\nd\ne';

const height = async (el: UiLocator) => (await el.boundingBox())?.height ?? Number.NaN;
const lineHeight = async (el: UiLocator) => Number.parseFloat(await style(el, 'line-height'));

test('the menu row box keeps its height as the reply changes', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithReply('ok') },
  ]);
  await openSessions(page, TASK);
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const row = (id = SESSION) =>
    page.locator(
      `${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}[data-session-id="${id}"]`,
    );
  const said = (id = SESSION) => row(id).locator(t('ade-session-last-said'));
  const rowH = async () => (await row().boundingBox())?.height ?? 0;
  const baseSaid = await height(said());
  expect(baseSaid).toBeCloseTo((await lineHeight(said())) * 3, 0);
  const baseRow = await rowH();
  for (const message of [LONG, LINES]) {
    control.respond(IPC.adeTaskSessions, sessionsWithReply(message));
    await emitSessions(page);
    expect(Math.abs((await height(said())) - baseSaid)).toBeLessThan(0.5);
    expect(Math.abs((await rowH()) - baseRow)).toBeLessThan(0.5);
  }
  // Cut with an ellipsis, not clipped under the fixed height.
  control.respond(IPC.adeTaskSessions, sessionsWithReply(LONGER));
  await emitSessions(page);
  await expect
    .poll(() => style(said().locator(t('ade-session-last-said-text')), 'text-overflow'))
    .toBe('ellipsis');
  const waiting = said('b1c2');
  await expect(waiting).toHaveText('No reply yet');
  expect(await height(waiting)).toBeLessThan(baseSaid);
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
