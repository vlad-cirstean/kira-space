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
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The agent's newest reply shows under its session on the task's Main tab, the Sessions tab and
// the plan card, two lines under its label, with the whole reply in a hover card.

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

test('the reply clamps to two lines under a label of its own', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt('first') },
  ]);
  await openSessions(page, TASK);
  await page.locator(t('ade-sessions-menu-trigger')).click();
  const said = page
    .locator(
      `${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}[data-session-id="${SESSION}"]`,
    )
    .locator(t('ade-session-last-said'));
  const label = said.locator(t('ade-session-last-said-label'));
  const reply = said.locator(t('ade-session-last-said-text'));
  expect(await style(reply, '-webkit-line-clamp')).toBe('2');
  await expect(label).toHaveText('Last said');
  await expect(reply).not.toContainText('Last said');
  expect(await style(label, 'color')).not.toBe(await style(reply, 'color'));
});

const LONG_REPLY = contract<{ text: string; at: number; cut: boolean }>(
  'ade-last-said',
  'AdeTaskService.SessionLastMessage#long',
);
const FINAL_LINE = LONG_REPLY.text.split('\n').at(-1) ?? '';

const cardSaid = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator(`${t('ade-card')}[data-task-id="${TASK}"] ${t('ade-card-last-said')}`);
const hoverCard = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator(t('ade-last-said-card'));

async function openReplyPlan(
  relaunch: Parameters<typeof openPlan>[0],
  key: Key,
  read: Record<string, unknown> = { response: LONG_REPLY },
) {
  return openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsAt(key) },
    { channel: IPC.adeTaskSessionLastMessage, ...read },
  ]);
}

test('contract: hovering a shortened reply reads the whole one once', async ({ relaunch }) => {
  const { window: page, control } = await openReplyPlan(relaunch, 'long');
  await expect(cardSaid(page)).toBeVisible();
  expect(calls(control, IPC.adeTaskSessionLastMessage)).toHaveLength(0);
  await cardSaid(page).hover();
  await expect(hoverCard(page).locator(t('ade-last-said-body'))).toContainText(FINAL_LINE);
  expect(calls(control, IPC.adeTaskSessionLastMessage)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSessionLastMessage)[0]?.args).toEqual({ sessionId: SESSION });
  await expect(page.locator(t('ade-last-said-cut'))).toHaveCount(0);

  // The pointer goes onto the card and wheels down to the last line.
  const past = async () => {
    const body = await hoverCard(page).locator(t('ade-last-said-body')).boundingBox();
    const card = await hoverCard(page).boundingBox();
    return (body?.y ?? 0) + (body?.height ?? 0) - ((card?.y ?? 0) + (card?.height ?? 0));
  };
  expect(await past()).toBeGreaterThan(0);
  await hoverCard(page).hover();
  await page.mouse.wheel(0, 2000);
  await expect.poll(past).toBeLessThanOrEqual(0);
  await expect(hoverCard(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(hoverCard(page)).toHaveCount(0);
});

test('the card draws inline code and a code block with its language', async ({ relaunch }) => {
  const reply = 'Run `make check` first:\n\n```sh\nmake check\n```\n';
  const { window: page } = await openReplyPlan(relaunch, 'long', {
    response: { ...LONG_REPLY, text: reply },
  });
  await cardSaid(page).hover();
  const body = hoverCard(page).locator(t('ade-last-said-body'));
  await expect(body).toContainText('Run make check first:');
  await expect(body).toContainText('make check');
});

test('a reply that fits shows in the card without a read; leaving or pressing hides it', async ({
  relaunch,
}) => {
  const { window: page, control } = await openReplyPlan(relaunch, 'replaced');
  await cardSaid(page).hover();
  await expect(hoverCard(page)).toContainText(text('replaced'));
  expect(calls(control, IPC.adeTaskSessionLastMessage)).toHaveLength(0);
  await page.locator(t('titlebar-app-title')).hover();
  await expect(hoverCard(page)).toHaveCount(0);
  await cardSaid(page).hover();
  await expect(hoverCard(page)).toBeVisible();
  await cardSaid(page).click();
  await expect(hoverCard(page)).toHaveCount(0);
});

test('a failed read keeps the excerpt and shows why; a cut reply says so', async ({ relaunch }) => {
  const { window: page, control } = await openReplyPlan(relaunch, 'long', {
    error: { code: 'E_NOT_FOUND', message: 'No such session.' },
  });
  await cardSaid(page).hover();
  await expect(page.locator(t('ade-last-said-error'))).toContainText('No such session');
  await expect(hoverCard(page).locator(t('ade-last-said-body'))).toContainText('Line 1:');

  await page.locator(t('titlebar-app-title')).hover();
  await expect(hoverCard(page)).toHaveCount(0);
  control.respond(IPC.adeTaskSessionLastMessage, { ...LONG_REPLY, cut: true });
  await cardSaid(page).hover();
  await expect.poll(() => calls(control, IPC.adeTaskSessionLastMessage).length).toBe(2);
  await expect(page.locator(t('ade-last-said-cut'))).toContainText('Shortened');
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
