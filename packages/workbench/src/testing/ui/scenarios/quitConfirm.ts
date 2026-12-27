import type { QuitStatus } from '@shared/domain/prompts';
import { expect } from '@workbench/testing/ui/driver/expect';
import { expectCatalogText, setPseudoLocale } from '../copyCoverage';
import { routed, showConfirmDialog } from '../prompts';
import type { ScenarioEnv } from './env';

type Env = ScenarioEnv<'lifecycleCancelQuit' | 'lifecycleConfirmQuit' | 'lifecycleQuitStatus'>;

// Quitting while work runs asks first: Stop all, Keep running (only when something can stay) or
// Cancel. Backend half: appflow TestQuitConfirm, adeflow TestQuitStopAll.
export function registerQuitScenarios(env: Env): void {
  const { test, contract, ipc: IPC } = env;

  const entry = routed('quit', 'app');
  const testid = (id: string) => `[data-testid="${id}"]`;

  async function open(
    relaunch: Parameters<Parameters<typeof test>[1]>[0]['relaunch'],
    status: QuitStatus,
    pseudo = false,
  ) {
    const { window: page, control } = await relaunch({
      control: [
        { channel: IPC.lifecycleQuitStatus, response: status },
        { channel: IPC.lifecycleConfirmQuit },
        { channel: IPC.lifecycleCancelQuit },
      ],
    });
    if (pseudo) await setPseudoLocale(page);
    return { page, control, dialog: await showConfirmDialog(page, entry) };
  }

  const confirms = (control: { log(): { channel: string; args?: unknown }[] }) =>
    control.log().filter((e) => e.channel === IPC.lifecycleConfirmQuit);
  const cancels = (control: { log(): { channel: string }[] }) =>
    control.log().filter((e) => e.channel === IPC.lifecycleCancelQuit);

  test('contract: nothing can keep running, so Stop all and Cancel are offered', async ({
    relaunch,
  }) => {
    const status = contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#asking');
    const { control, dialog } = await open(relaunch, status);
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      '1 agent and 1 script are running.',
    );
    await expect(dialog.locator(testid('confirm-dialog-confirm'))).toHaveText('Stop all');
    await expect(dialog.locator(testid('confirm-dialog-cancel'))).toHaveText('Cancel');
    await expect(dialog.locator(testid('confirm-dialog-secondary'))).toHaveCount(0);

    await dialog.locator(testid('confirm-dialog-confirm')).click();
    await expect.poll(() => confirms(control).map((e) => e.args)).toEqual([{ work: 'stop' }]);
    expect(cancels(control)).toHaveLength(0);
  });

  test('contract: runner work can keep running, so Keep running is offered', async ({
    relaunch,
  }) => {
    const status = contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#runner');
    const { control, dialog } = await open(relaunch, status);
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      '1 agent is running.',
    );
    await expect(dialog.locator(testid('confirm-dialog-secondary'))).toHaveText('Keep running');

    await dialog.locator(testid('confirm-dialog-secondary')).click();
    await expect.poll(() => confirms(control).map((e) => e.args)).toEqual([{ work: 'keep' }]);
    expect(cancels(control)).toHaveLength(0);
  });

  test('part of the work cannot keep running: the dialog says so', async ({ relaunch }) => {
    const { dialog } = await open(relaunch, {
      asking: true,
      agents: 2,
      runs: 0,
      scripts: 0,
      other: 0,
      keepable: 1,
      unsaved: 0,
    });
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      '2 agents are running. Some of it can’t keep running and will stop.',
    );
  });

  test('contract: unsaved files alone ask to discard and quit', async ({ relaunch }) => {
    const status = contract<QuitStatus>('unsaved-close', 'LifecycleService.QuitStatus#asking');
    const { control, dialog } = await open(relaunch, status);
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      '3 files have unsaved changes. Quitting discards them.',
    );
    await expect(dialog.locator(testid('confirm-dialog-confirm'))).toHaveText('Discard and quit');
    await expect(dialog.locator(testid('confirm-dialog-secondary'))).toHaveCount(0);
    await dialog.locator(testid('confirm-dialog-confirm')).click();
    await expect.poll(() => confirms(control).map((e) => e.args)).toEqual([{ work: 'stop' }]);
  });

  test('copy: the dialog text comes from the catalog', async ({ relaunch }) => {
    const status = contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#runner');
    const { dialog } = await open(relaunch, { ...status, keepable: 0 }, true);
    await expect(dialog.locator(testid('confirm-dialog-confirm'))).toBeVisible();
    await expectCatalogText(dialog);
  });

  for (const how of ['Cancel', 'X', 'Escape'] as const) {
    test(`${how} cancels the quit`, async ({ relaunch }) => {
      const status = contract<QuitStatus>('quit-confirm', 'LifecycleService.QuitStatus#runner');
      const { page, control, dialog } = await open(relaunch, status);
      if (how === 'Cancel') await dialog.locator(testid('confirm-dialog-cancel')).click();
      else if (how === 'X') await dialog.locator(testid('confirm-dialog-close')).click();
      else await page.keyboard.press('Escape');
      await expect.poll(() => cancels(control).length).toBe(1);
      expect(confirms(control)).toHaveLength(0);
    });
  }
}
