import { expect, test } from './fixtures';
import { openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Panel edit forward: pending panel edits offered to running agents. Contract ade-panel-forward;
// backend half adeflow TestPanelForward.

const TASK = 'T_alerts';

interface OfferFx {
  items: { key: string; kind: string; label: string; at: number }[];
  targets: { sessionId: string; badge: string }[];
  unreachable: number;
  dropped: number;
  preview: string;
}

const pending = (): OfferFx =>
  contract<OfferFx>('ade-panel-forward', 'AdeTaskService.PanelForward#pending');
const noAgent = (): OfferFx => ({ ...pending(), targets: [] });
const EMPTY: OfferFx = {
  items: [],
  targets: [],
  unreachable: 0,
  dropped: 0,
  preview: '',
};

test('no pending edit: no forward bar', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-panel-forward-bar'))).toHaveCount(0);
});

test('contract: the bar names the step, lists each change and previews the exact message', async ({
  relaunch,
}) => {
  const fx = pending();
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskPanelForward, response: fx },
  ]);
  await openTask(page, TASK);
  const bar = page.locator(t('ade-panel-forward-bar'));
  await expect(bar).toBeVisible();
  await expect(bar.locator(t('ade-panel-forward-text'))).toContainText('3 panel changes');
  for (const it of fx.items) {
    await expect(bar.locator(t('ade-panel-forward-items'))).toContainText(it.label);
  }
  await expect(bar.locator(t('ade-panel-forward'))).toContainText('Send to 1 agent');
  await expect(bar.locator(t('ade-panel-forward-preview'))).toBeHidden();
  await bar.locator(t('ade-panel-forward-toggle')).click();
  await expect(bar.locator(t('ade-panel-forward-preview'))).toHaveText(fx.preview);
  await bar.locator(t('ade-panel-forward-toggle')).focus();
  await page.keyboard.press('Enter');
  await expect(bar.locator(t('ade-panel-forward-preview'))).toBeHidden();
  await page.keyboard.press(' ');
  await expect(bar.locator(t('ade-panel-forward-preview'))).toBeVisible();
  await page.locator(t('ade-panel-tab-activity')).click();
  await expect(bar).toBeVisible();
});

test('contract: Forward sends ForwardPanelEdits with the task and the bar hides', async ({
  relaunch,
}) => {
  const sent = contract<{ sent: string[]; ended: string[]; failed: unknown[] }>(
    'ade-panel-forward',
    'AdeTaskService.ForwardPanelEdits',
  );
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskPanelForward, response: pending() },
    { channel: IPC.adeTaskForwardPanelEdits, response: sent },
  ]);
  await openTask(page, TASK);
  control.respond(IPC.adeTaskPanelForward, EMPTY);
  await page.locator(t('ade-panel-forward')).click();
  await expect.poll(() => calls(control, IPC.adeTaskForwardPanelEdits)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskForwardPanelEdits)[0]?.args).toEqual({ taskId: TASK });
  await expect(page.locator(t('ade-panel-forward-bar'))).toHaveCount(0);
  await expect(page.locator(t('ade-panel-forward-failed'))).toHaveCount(0);
});

test('a partial failure names the session that did not take the message', async ({ relaunch }) => {
  const fx = pending();
  const target = fx.targets[0];
  if (!target) throw new Error('contract offer has no target');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskPanelForward, response: fx },
    {
      channel: IPC.adeTaskForwardPanelEdits,
      response: {
        sent: ['other'],
        ended: [],
        failed: [{ sessionId: target.sessionId, error: 'terminal closed' }],
      },
    },
  ]);
  await openTask(page, TASK);
  await page.locator(t('ade-panel-forward')).click();
  const alert = page.locator(t('ade-panel-forward-failed'));
  await expect(alert).toContainText(target.badge);
  await expect(alert).toContainText('terminal closed');
});

test('no live agent: Forward is disabled and the tooltip says so', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskPanelForward, response: noAgent() },
  ]);
  await openTask(page, TASK);
  const send = page.locator(t('ade-panel-forward'));
  await expect(send).toBeDisabled();
  await send.hover({ force: true });
  await expect(page.getByRole('tooltip')).toContainText('No agent session is running');
  expect(calls(control, IPC.adeTaskForwardPanelEdits)).toHaveLength(0);
});

test('Dismiss sends DismissPanelEdits and the bar hides', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskPanelForward, response: pending() },
  ]);
  await openTask(page, TASK);
  control.respond(IPC.adeTaskPanelForward, EMPTY);
  await page.locator(t('ade-panel-forward-dismiss')).click();
  await expect.poll(() => calls(control, IPC.adeTaskDismissPanelEdits)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskDismissPanelEdits)[0]?.args).toEqual({ taskId: TASK });
  await expect(page.locator(t('ade-panel-forward-bar'))).toHaveCount(0);
});

test('a saved change shows the bar after the board push refetches the offer', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-panel-forward-bar'))).toHaveCount(0);
  control.respond(IPC.adeTaskPanelForward, pending());
  const title = page.locator(t('ade-panel-title'));
  await title.fill('Renamed task');
  await title.blur();
  await expect(page.locator(t('ade-panel-forward-bar'))).toBeVisible();
});
