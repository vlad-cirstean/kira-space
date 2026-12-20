import { expect, test } from './fixtures';
import { adeCard, emitAgentEvent, emitAgentSessions, openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The question chip in a task's status cell is the one needs-you control: it opens the waiting
// session. The `!` badges on cards and branch rows are gone. The backend half is the
// focus-session call asserted here; no new wire shape.

const chip = (id: string) => `${adeCard(id)} ${t('ade-task-status')}[data-kind="question"]`;

async function waiting(page: Parameters<typeof emitAgentSessions>[0]): Promise<void> {
  await emitAgentSessions(page, ['term-9ab0']);
  await emitAgentEvent(page, 'term-9ab0', 'Notification');
}

test('the question chip opens the waiting session once', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await waiting(page);
  const button = page.locator(chip('T_auth'));
  await expect(button).toHaveJSProperty('tagName', 'BUTTON');
  await button.dblclick();
  await expect.poll(() => calls(control, IPC.adeTaskFocusSession)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskFocusSession)[0]?.args).toMatchObject({
    sessionId: '9ab0',
    taskId: 'T_auth',
  });
});

test('the cell tooltip names the branch of the question', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await waiting(page);
  await page.locator(chip('T_auth')).hover();
  const row = page.locator(t('tooltip-details')).first().locator('[data-label="Question"]');
  await expect(row).toBeVisible();
  await expect(row).toContainText('feat/oauth-login');
});

test('no ! badge on a card, a branch row or the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await waiting(page);
  await expect(page.locator(chip('T_auth'))).toBeVisible();
  await openTask(page, 'T_auth');
  await expect(page.locator(t('ade-attention'))).toHaveCount(0);
});

test('Enter on the chip opens the session and does not select the card', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await waiting(page);
  await page.locator(chip('T_auth')).focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskFocusSession)).toHaveLength(1);
  await expect(page.locator(adeCard('T_auth'))).not.toHaveAttribute('aria-current', 'true');
});

test('the panel header shows the same chip as a button', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await waiting(page);
  await openTask(page, 'T_auth');
  await expect(
    page.locator(`${t('ade-task')} ${t('ade-task-status')}[data-kind="question"]`),
  ).toHaveJSProperty('tagName', 'BUTTON');
});
