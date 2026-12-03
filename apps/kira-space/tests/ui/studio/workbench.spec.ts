import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';

// Only the two scenarios below assert pure rendering with no relaunch-persistence claim.

test('the workbench is inset from the window edge on two sides, none from the title bar (P31 D8)', async ({
  kira,
}) => {
  const { window } = kira;
  const shell = window.locator('.workbench-shell');
  const padding = await shell.evaluate((el) => {
    const style = getComputedStyle(el);
    return {
      top: style.paddingTop,
      right: style.paddingRight,
      bottom: style.paddingBottom,
      left: style.paddingLeft,
    };
  });
  expect(padding.top).toBe('0px');
  expect(padding.right).toBe('6px');
  expect(padding.left).toBe('6px');
  expect(padding.bottom).toBe('2px');

  const [shellBox, projectBox] = await Promise.all([
    shell.boundingBox(),
    window.locator('[data-testid="project-panel"]').boundingBox(),
  ]);
  if (!shellBox || !projectBox) throw new Error('bounding boxes not found');
  expect(projectBox.x - shellBox.x).toBeGreaterThanOrEqual(6);
});

// P42 F17: Chromium's own unstyled default for this pseudo-element is opaque white, which
// survives every theme (it uses none of this app's own tokens) until base.css overrides it.
test("the scrollbar corner is not left at Chromium's opaque-white default (P42 F17)", async ({
  kira,
}) => {
  const { window } = kira;
  const corner = await window.evaluate(
    () => getComputedStyle(document.documentElement, '::-webkit-scrollbar-corner').backgroundColor,
  );
  expect(corner).not.toBe('rgb(255, 255, 255)');
});

test('the title bar has a New window button, rightmost of the action row, that calls WindowsService.OpenNew once per click', async ({
  relaunch,
}) => {
  const { window, control } = await relaunch({
    control: [{ channel: IPC.windowsOpenNew, response: null }],
  });
  const newWindow = window.locator('[data-testid="new-window"]');
  await expect(newWindow).toBeVisible();
  await expect(newWindow).toHaveAttribute('aria-label', 'New window');
  await expect(newWindow).toHaveText('');

  // DOM order: Connections, Operations, Settings, keep-awake, New window (P87's own reorder).
  const testIds = await window
    .locator(
      '[data-testid="toggle-project-panel"], [data-testid="toggle-operations-panel"], ' +
        '[data-testid="open-settings"], [data-testid="toggle-keep-awake"], [data-testid="new-window"]',
    )
    .evaluateAll((els) => els.map((el) => el.getAttribute('data-testid')));
  expect(testIds).toEqual([
    'toggle-project-panel',
    'toggle-operations-panel',
    'open-settings',
    'toggle-keep-awake',
    'new-window',
  ]);

  const openNewCalls = () => control.log().filter((e) => e.channel === IPC.windowsOpenNew);
  expect(openNewCalls()).toHaveLength(0);
  await newWindow.click();
  await expect.poll(() => openNewCalls().length).toBe(1);
});

test('the keep-awake button toggles on click, calling KeepAwakeService.SetManual once with {enabled: true}', async ({
  relaunch,
}) => {
  const { window, control } = await relaunch({
    control: [
      {
        channel: IPC.keepAwakeSetManual,
        response: { manual: true, supported: true, error: '' },
      },
    ],
  });
  const button = window.locator('[data-testid="toggle-keep-awake"]');
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute('aria-pressed', 'false');

  const setManualCalls = () => control.log().filter((e) => e.channel === IPC.keepAwakeSetManual);
  expect(setManualCalls()).toHaveLength(0);
  await button.click();
  await expect.poll(() => setManualCalls().length).toBe(1);
  expect(setManualCalls()[0]?.args).toEqual({ enabled: true });

  await expect(button).toHaveAttribute('aria-pressed', 'true');
});

// The cross-window broadcast: a ChannelKeepAwake event with no click at all still turns the
// button on — nothing else in this file covers a push-driven (not click-driven) title-bar state.
test('the keep-awake button turns on from a ChannelKeepAwake broadcast with no click', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  const button = window.locator('[data-testid="toggle-keep-awake"]');
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute('aria-pressed', 'false');

  await emitWailsEvent(window, IPC.keepAwake, { manual: true, supported: true, error: '' });

  await expect(button).toHaveAttribute('aria-pressed', 'true');
});
