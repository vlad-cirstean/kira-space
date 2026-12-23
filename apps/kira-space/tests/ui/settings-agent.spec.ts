import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// Keep-awake while Claude Code runs is a Space setting, saved with the dialog.

test('the Claude Code switch saves agent.keepAwakeWithAgents with the dialog', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator('[data-testid="settings-section-Agent"]').click();
  const sw = page.locator('[data-testid="settings-agent-keep-awake"]');
  await expect(sw).toHaveAttribute('aria-checked', 'false');
  await sw.click();
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  expect(control.log().some((e) => e.channel === IPC.settingsSet)).toBe(false);

  await page.locator('[data-testid="settings-save"]').click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual({ patch: { agent: { keepAwakeWithAgents: true } } });
});
