import type { AppMetricsSample } from '@shared/protocol/events';
import { expect, insideAt, part, scroll, style, test } from './fixtures';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { expectOn } from './support/toggleGroup';
import { cssColour, interfaceFont } from './support/twoDrivers';
import type { ControlSnapshot } from './support/types';

const TAB_A = {
  id: 'tab-a',
  connectionId: null,
  path: '',
  order: 0,
  active: true,
  workspaceId: null,
  kind: 'terminal',
  state: {
    cwd: '/tmp/a',
    codeRepoId: '',
    command: '',
    label: 'Tab A',
    color: 'none',
    launchKind: 'shell',
  },
};
const TAB_B = {
  id: 'tab-b',
  connectionId: null,
  path: '',
  order: 1,
  active: false,
  workspaceId: null,
  kind: 'terminal',
  state: {
    cwd: '/tmp/b',
    codeRepoId: '',
    command: '',
    label: 'Tab B',
    color: 'none',
    launchKind: 'shell',
  },
};
const TWO_TABS: ControlSnapshot[] = [
  { channel: IPC.tabsList, response: [TAB_A, TAB_B] },
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  { channel: IPC.terminalClose, response: null },
];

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

  const actionButtons = await window
    .locator(
      '[data-testid="toggle-project-panel"], [data-testid="toggle-operations-panel"], ' +
        '[data-testid="open-settings"], [data-testid="toggle-keep-awake"], ' +
        '[data-testid="new-window"]',
    )
    .all();
  const testIds = await Promise.all(actionButtons.map((el) => el.getAttribute('data-testid')));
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

test('the title bar title sits inside the drag region, clear of the window controls', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window } = await relaunch();
  const title = window.locator('[data-testid="titlebar-app-title"]');
  const bar = window.locator(':has(> [data-testid="titlebar-app-title"])');
  const offset = (await title.boundingBox())!.x - (await bar.boundingBox())!.x;
  const inset = Number.parseFloat(await style(bar, 'padding-left'));
  expect(inset).toBe(84);
  expect(offset).toBe(inset);
  expect((await style(title, '--wails-draggable')).trim()).toBe('drag');
});

// The desktop bar drags its window by the press on itself, so the title sits in it, uncovered.
test('the title bar title sits inside the drag region, clear of the window controls @desktop', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  const title = window.locator('[data-testid="titlebar-app-title"]');
  const bar = window.locator('[data-testid="titlebar"]');
  await expect(title).toBeVisible();
  const titleBox = (await title.boundingBox())!;
  const barBox = (await bar.boundingBox())!;
  expect(titleBox.x - barBox.x).toBe(84);
  expect(titleBox.y).toBeGreaterThanOrEqual(barBox.y);
  expect(titleBox.y + titleBox.height).toBeLessThanOrEqual(barBox.y + barBox.height);
  // Nothing that takes a press of its own stands over the title.
  for (const control of ['mode-tab', 'toggle-project-panel']) {
    const at = (await window.locator(`[data-testid="${control}"]`).first().boundingBox())!;
    expect(at.x).toBeGreaterThanOrEqual(titleBox.x + titleBox.width);
  }
  const middle = titleBox.y + titleBox.height / 2;
  for (const x of [titleBox.x + 1, titleBox.x + titleBox.width - 1]) {
    expect(await insideAt(window, x, middle, 'titlebar')).toBe(true);
  }
});

test('the title bar shows Kira Space first, clear of the switcher and the actions', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  const title = window.locator('[data-testid="titlebar-app-title"]');
  await expect(title).toHaveText('Kira Space');

  const bar = window.locator(':has(> [data-testid="titlebar-app-title"])');
  expect(await bar.locator(':scope > *').first().getAttribute('data-testid')).toBe(
    'titlebar-app-title',
  );

  await window.setViewportSize({ width: 1024, height: 640 });
  const box = async (sel: string, parent: boolean) => {
    const found = window.locator(parent ? `:has(> ${sel})` : sel).first();
    const r = (await found.boundingBox())!;
    return { left: r.x, right: r.x + r.width };
  };
  const titleBox = await box('[data-testid="titlebar-app-title"]', false);
  const switcher = await box('[data-testid="mode-tab"]', true);
  const actions = await box('[data-testid="toggle-project-panel"]', true);
  expect(titleBox.right).toBeLessThanOrEqual(switcher.left);
  expect(switcher.right).toBeLessThanOrEqual(actions.left);
  const size = await scroll(title).read();
  expect(size.width <= size.clientWidth).toBe(true);
});

test('the keep-awake button is hidden when unsupported, shown and toggleable when supported', async ({
  relaunch,
}) => {
  const unsupported = await relaunch({
    control: [
      { channel: IPC.keepAwakeStatus, response: { manual: false, supported: false, error: '' } },
    ],
  });
  await expect(unsupported.window.locator('[data-testid="toggle-keep-awake"]')).toHaveCount(0);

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
  await button.click();
  await expect.poll(() => setManualCalls().length).toBe(1);
  expect(setManualCalls()[0]?.args).toEqual({ enabled: true });
  await expect(button).toHaveAttribute('aria-pressed', 'true');
});

test('the keep-awake button turns on from a pushed kira:keepAwake:changed event with no click', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  const button = window.locator('[data-testid="toggle-keep-awake"]');
  await expect(button).toHaveAttribute('aria-pressed', 'false');

  await emitWailsEvent(window, IPC.keepAwake, { manual: true, supported: true, error: '' });

  await expect(button).toHaveAttribute('aria-pressed', 'true');
});

const METRICS: AppMetricsSample = {
  cpuPercent: 4.0,
  memoryBytes: 600 * 1024 * 1024,
  logicalCPUs: 8,
  processCount: 9,
  app: { cpuPercent: 1.2, memoryBytes: 400 * 1024 * 1024, processCount: 4 },
  agents: { cpuPercent: 2.2, memoryBytes: 112 * 1024 * 1024, processCount: 3 },
  scripts: { cpuPercent: 0.6, memoryBytes: 88 * 1024 * 1024, processCount: 2 },
};

test('a pushed kira:app:metrics sample renders CPU and memory, with App, Agents and Scripts in the tooltip', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  await expect(window.locator('[data-testid="app-metrics"]')).toHaveCount(0);

  await emitWailsEvent(window, IPC.appMetrics, METRICS);

  await expect(window.locator('[data-testid="app-metrics"]')).toBeVisible();
  await expect(window.locator('[data-testid="app-metrics-cpu"]')).toHaveText('4.0%');

  const trigger = window.locator('[data-testid="app-metrics"]');
  await trigger.hover();
  await expect(window.locator('[data-testid="tooltip-details-title"]')).toHaveText(
    'Kira Space resource use',
  );
  const row = (label: string) =>
    window.locator(`[data-testid="tooltip-details-row"][data-label="${label}"]`);
  await expect(row('Cores')).toContainText('8');
  const cell = (group: string, col: string) =>
    window.locator(`[data-testid="app-metrics-row"][data-group="${group}"] [data-col="${col}"]`);
  await expect(cell('app', 'cpu')).toHaveText('1.2%');
  await expect(cell('app', 'memory')).toContainText('400');
  await expect(cell('app', 'processes')).toHaveText('4');
  await expect(cell('agents', 'cpu')).toHaveText('2.2%');
  await expect(cell('agents', 'memory')).toContainText('112');
  await expect(cell('agents', 'processes')).toHaveText('3');
  await expect(cell('scripts', 'cpu')).toHaveText('0.6%');
  await expect(cell('scripts', 'memory')).toContainText('88');
  await expect(cell('scripts', 'processes')).toHaveText('2');
  await expect(cell('total', 'cpu')).toHaveText('4.0%');
  await expect(cell('total', 'memory')).toContainText('600');
  await expect(cell('total', 'processes')).toHaveText('9');
  await expect(
    window.locator('[data-testid="app-metrics-row"][data-group="scripts"]'),
  ).toContainText('Scripts');
  const rows = await window.locator('[data-testid="app-metrics-row"]').all();
  expect(await Promise.all(rows.map((el) => el.getAttribute('data-group')))).toEqual([
    'app',
    'agents',
    'scripts',
    'total',
  ]);
  await expect(window.locator('[data-testid="tooltip-details-hint"]')).toHaveText(
    'CPU is a share of total capacity. Agents and scripts include their subprocesses. Updates every 5 seconds.',
  );

  const tipSel = '[data-slot="tooltip-content"][data-variant="default"]';
  await expect(window.locator(`[data-slot="tooltip-content"] ${part('icon-svg')}`)).toHaveCount(0);
  const [tip, box] = await Promise.all([
    window.locator(tipSel).boundingBox(),
    trigger.boundingBox(),
  ]);
  if (!(tip && box)) throw new Error('tooltip or trigger not laid out');
  const gap = Math.max(box.y - (tip.y + tip.height), tip.y - (box.y + box.height));
  expect(gap).toBeGreaterThanOrEqual(3.5);
});

test('the metrics readout takes the interface font and its tooltip the elevated ground', async ({
  relaunch,
}) => {
  const { window } = await relaunch();
  await emitWailsEvent(window, IPC.appMetrics, METRICS);
  await expect(window.locator('[data-testid="app-metrics-cpu"]')).toHaveText('4.0%');

  const family = (selector: string) => style(window.locator(selector).first(), 'font-family');
  expect(await family('[data-testid="app-metrics-cpu"]')).toBe(await interfaceFont(window));

  await window.locator('[data-testid="app-metrics"]').hover();
  await expect(window.locator('[data-testid="tooltip-details-title"]')).toBeVisible();
  const tipSel = '[data-slot="tooltip-content"][data-variant="default"]';
  await expect(window.locator(tipSel)).toHaveCSS(
    'background-color',
    await cssColour(window, '--kira-bg-elevated'),
  );
});

test('kira:menu:openSettings opens the Settings dialog', async ({ relaunch }) => {
  const { window } = await relaunch();
  await expect(window.locator('[data-testid="settings-dialog"]')).toHaveCount(0);

  await emitWailsEvent(window, IPC.openSettings, undefined);

  await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();
});

test('the date-format choice shows its real value on open (P117 S2)', async ({ relaunch }) => {
  const { window } = await relaunch();
  await window.click('[data-testid="open-settings"]');
  await expect(window.locator('[data-testid="settings-dialog"]')).toBeVisible();

  await expectOn(window.locator('[data-testid="settings-date-format-relative"]'));
});

test('kira:menu:toggleProjectPanel toggles the project panel', async ({ relaunch }) => {
  const { window } = await relaunch();
  const panel = window.locator('[data-testid="project-panel"]');
  await expect(panel).toBeVisible();

  await emitWailsEvent(window, IPC.toggleProjectPanel, undefined);
  await expect(panel).toHaveCount(0);

  await emitWailsEvent(window, IPC.toggleProjectPanel, undefined);
  await expect(panel).toBeVisible();
});

test('kira:menu:toggleOperationsPanel toggles the operations dock', async ({ relaunch }) => {
  const { window } = await relaunch();
  const dock = window.locator('[data-testid="operations-panel"]');
  await expect(dock).toHaveCount(0);

  await emitWailsEvent(window, IPC.toggleOperationsPanel, undefined);
  await expect(dock).toBeVisible();

  await emitWailsEvent(window, IPC.toggleOperationsPanel, undefined);
  await expect(dock).toHaveCount(0);
});

test('kira:menu:tabNext activates the next tab in the active workspace', async ({ relaunch }) => {
  const { window } = await relaunch({ control: TWO_TABS });
  const activeTab = () => window.locator('[data-testid="tab"][data-active="true"]');
  await expect(activeTab()).toHaveAttribute('data-tab-id', 'tab-a');

  await emitWailsEvent(window, IPC.tabNext, undefined);

  await expect(activeTab()).toHaveAttribute('data-tab-id', 'tab-b');
});

test('kira:menu:tabClose closes the active tab', async ({ relaunch }) => {
  const { window } = await relaunch({ control: TWO_TABS });
  await expect(window.locator('[data-testid="tab"]')).toHaveCount(2);

  await emitWailsEvent(window, IPC.tabClose, undefined);

  const remaining = window.locator('[data-testid="tab"]');
  await expect(remaining).toHaveCount(1);
  await expect(remaining).toHaveAttribute('data-tab-id', 'tab-b');
});
