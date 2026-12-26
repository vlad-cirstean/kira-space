import { expect, part, style, studioTest as test, webEval } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';

test('the workbench is inset from the window edge on two sides, none from the title bar (P31 D8)', {
  tag: '@web',
}, async ({ kira }) => {
  const { window } = kira;
  const shell = window.locator(`${part('workbench-shell')}`);
  const [top, right, bottom, left] = await Promise.all(
    ['top', 'right', 'bottom', 'left'].map((side) => style(shell, `padding-${side}`)),
  );
  const padding = { top, right, bottom, left };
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

// Chromium's unstyled default for this pseudo-element is opaque white until base.css overrides it.
test("the scrollbar corner is not left at Chromium's opaque-white default (P42 F17)", {
  tag: '@web',
}, async ({ kira }) => {
  const { window } = kira;
  const corner = await webEval(
    window,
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

  const buttons = await window
    .locator(
      '[data-testid="toggle-project-panel"], [data-testid="toggle-operations-panel"], ' +
        '[data-testid="open-settings"], [data-testid="toggle-keep-awake"], [data-testid="new-window"]',
    )
    .all();
  const testIds = await Promise.all(buttons.map((el) => el.getAttribute('data-testid')));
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

// Cross-window broadcast: a ChannelKeepAwake event with no click still turns the button on.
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

test('the workbench is inset from the window edge on the sides and bottom only @desktop', async ({
  kira,
}) => {
  const { window } = kira;
  // GPUI marks state no padding: the insets are read off the shell's children.
  const box = async (id: string) => {
    const found = await window.locator(`[data-testid="${id}"]`).boundingBox();
    if (!found) throw new Error(`${id}: no box`);
    return found;
  };
  const shell = await box('workbench-shell');
  const split = await box('workbench-shell-split-bottom');
  const bar = await box('status-bar');
  expect(split.y - shell.y).toBe(0);
  expect(split.x - shell.x).toBe(6);
  expect(shell.x + shell.width - (split.x + split.width)).toBe(6);
  expect(shell.y + shell.height - (bar.y + bar.height)).toBe(2);
  expect((await box('project-panel')).x - shell.x).toBeGreaterThanOrEqual(6);
});
