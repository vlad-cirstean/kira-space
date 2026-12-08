import { expect } from '@playwright/test';
import type { WorkSummary } from '@shared/domain/prompts';
import { expectCatalogText, setPseudoLocale } from '../copyCoverage';
import { emitWailsEvent } from '../mockRuntime';
import { emitPrompts, routed } from '../prompts';
import type { ScenarioEnv } from './env';

type Env = ScenarioEnv<
  'commandPalette' | 'workAskStopAll' | 'workDismissStopAll' | 'workLive' | 'workStopAll'
>;

// Stop all asks first, over every host. Backend half: adeflow TestStopAllWork.
export function registerStopWorkScenarios(env: Env): void {
  const { test, contract, ipc: IPC } = env;

  const entry = routed('stop-work', 'all');
  const testid = (id: string) => `[data-testid="${id}"]`;

  async function open(
    relaunch: Parameters<Parameters<typeof test>[1]>[0]['relaunch'],
    summary: WorkSummary,
    pseudo = false,
  ) {
    const { window: page, control } = await relaunch({
      control: [
        { channel: IPC.workLive, response: summary },
        { channel: IPC.workStopAll },
        { channel: IPC.workDismissStopAll },
        { channel: IPC.workAskStopAll },
      ],
    });
    if (pseudo) await setPseudoLocale(page);
    await emitPrompts(page, [entry]);
    const dialog = page.locator(testid('confirm-dialog'));
    await expect(dialog).toBeVisible();
    return { page, control, dialog };
  }

  const calls = (control: { log(): { channel: string; args?: unknown }[] }, channel: string) =>
    control.log().filter((e) => e.channel === channel);

  test('contract: the dialog lists the live work and Stop all stops it', async ({ relaunch }) => {
    const summary = contract<WorkSummary>('stop-work', 'WorkService.Live#running');
    const { control, dialog } = await open(relaunch, summary);
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      '1 agent, 1 script, and 1 other process are running.',
    );
    await dialog.locator(testid('confirm-dialog-confirm')).click();
    await expect
      .poll(() => calls(control, IPC.workStopAll).map((e) => e.args))
      .toEqual([{ host: '' }]);
    expect(calls(control, IPC.workDismissStopAll)).toHaveLength(0);
  });

  test('Cancel dismisses the dialog without stopping', async ({ relaunch }) => {
    const summary = contract<WorkSummary>('stop-work', 'WorkService.Live#running');
    const { control, dialog } = await open(relaunch, summary);
    await dialog.locator(testid('confirm-dialog-cancel')).click();
    await expect
      .poll(() => calls(control, IPC.workDismissStopAll).map((e) => e.args))
      .toEqual([{ host: '' }]);
    expect(calls(control, IPC.workStopAll)).toHaveLength(0);
  });

  test('nothing running: the dialog says so and Stop all is disabled', async ({ relaunch }) => {
    const { dialog } = await open(relaunch, {
      agents: 0,
      runs: 0,
      scripts: 0,
      other: 0,
      keepable: 0,
      hosts: [],
    });
    await expect(dialog.locator(testid('confirm-dialog-message'))).toHaveText(
      'Nothing is running.',
    );
    await expect(dialog.locator(testid('confirm-dialog-confirm'))).toBeDisabled();
  });

  test('copy: the dialog text comes from the catalog', async ({ relaunch }) => {
    const summary = contract<WorkSummary>('stop-work', 'WorkService.Live#running');
    const { dialog } = await open(relaunch, summary, true);
    await expect(dialog.locator(testid('confirm-dialog-confirm'))).toBeVisible();
    await expectCatalogText(dialog);
  });

  test('the command palette lists Stop all and asks for it', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: [{ channel: IPC.workAskStopAll }],
    });
    await emitWailsEvent(page, IPC.commandPalette, undefined);
    await page
      .locator('[data-testid="command-palette-item"][data-command-id="work.stopAll"]')
      .click();
    await expect
      .poll(() => calls(control, IPC.workAskStopAll).map((e) => e.args))
      .toEqual([{ host: '' }]);
  });
}
