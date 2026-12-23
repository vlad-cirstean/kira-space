import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';

// The "Agent rules" switches in Settings: defaults, Save and reset to default.

const RULES = [
  { leaf: 'stopGate', testid: 'settings-agent-stop-gate', on: false },
  { leaf: 'confirmTaskCreate', testid: 'settings-agent-confirm-task-create', on: false },
  { leaf: 'stepAgentsSpawn', testid: 'settings-agent-step-agents-spawn', on: true },
] as const;

const t = (id: string) => `[data-testid="${id}"]`;

test('the three rule switches start at their defaults', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-section-Agent')).click();
  for (const r of RULES) {
    await expect(page.locator(t(r.testid))).toHaveAttribute('aria-checked', String(r.on));
  }
});

test('flipping every switch saves each leaf', async ({ relaunch }) => {
  const { window: page, control } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-section-Agent')).click();
  for (const r of RULES) await page.locator(t(r.testid)).click();
  await page.locator(t('settings-save')).click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual({
      patch: { agent: Object.fromEntries(RULES.map((r) => [r.leaf, !r.on])) },
    });
});

test('reset returns a flipped rule to its default', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-section-Agent')).click();
  await page.locator(t('settings-agent-step-agents-spawn')).click();
  await page.locator(t('settings-reset-agent-stepAgentsSpawn')).click();
  await expect(page.locator(t('settings-agent-step-agents-spawn'))).toHaveAttribute(
    'aria-checked',
    'true',
  );
});
