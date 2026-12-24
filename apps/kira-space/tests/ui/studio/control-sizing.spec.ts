import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { defaultSettings, defaultSettings as spaceDefaults } from '../../support/appConstants';
import {
  expect,
  part,
  studioTest as test,
  type UiLocator,
  type UiPage,
  style as uiStyle,
  webEval,
} from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { modeTab, openHttpModeAndNewRequest } from './support/apiMode';
import { connectAndExpand, connectionCreateArgs, openConsoleFromMenu } from './support/connect';
import { newConnectionControl, postgresCreateArgs } from './support/connectionArgs';
import { executeSnap, numberPage } from './support/consolePages';
import { typeInto } from './support/editor';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

const CONNECTION_ID = 'conn-control-sizing';
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Sizing DB', 'blue');

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(postgresCreateArgs('Sizing DB'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

// Heights at the default font size.
const CONTROL_H = 22;
const CONTROL_H_LG = 26;
const BAR_H = 34;

async function connectAndOpenGrid(page: UiPage): Promise<void> {
  await connectAndExpand(page, 'Sizing DB');

  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
}

function rootVar(page: UiPage, name: string): Promise<number> {
  return webEval(
    page,
    (n) => {
      // `getComputedStyle` keeps calc() literal in custom properties; --kira-t-sm/-lg need a real
      // property to reduce it.
      const probe = document.createElement('div');
      probe.style.cssText = `position:absolute;visibility:hidden;width:var(${n})`;
      document.documentElement.appendChild(probe);
      const value = Number.parseFloat(getComputedStyle(probe).width);
      probe.remove();
      return value;
    },
    name,
  );
}

test('the control height variables hold the sizes the boxes are held to', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { window: page } = await relaunch();
  await expect(page.locator('[data-testid="open-settings"]')).toBeVisible();
  expect(await rootVar(page, '--kira-control-h')).toBeCloseTo(CONTROL_H, 0);
  expect(await rootVar(page, '--kira-control-h-lg')).toBeCloseTo(CONTROL_H_LG, 0);
  expect(await rootVar(page, '--kira-bar-h')).toBeCloseTo(BAR_H, 0);
});

async function expectFocusRing(el: UiLocator): Promise<void> {
  const readStyle = async () => ({
    outlineStyle: await uiStyle(el, 'outline-style'),
    outlineWidth: await uiStyle(el, 'outline-width'),
    outlineOffset: await uiStyle(el, 'outline-offset'),
    outlineColor: await uiStyle(el, 'outline-color'),
    boxShadow: await uiStyle(el, 'box-shadow'),
  });
  await expect.poll(async () => (await readStyle()).outlineColor).toBe('rgb(161, 161, 170)');
  const style = await readStyle();
  expect(style.outlineStyle).toBe('solid');
  expect(style.outlineWidth).toBe('1px');
  expect(style.outlineOffset).toBe('-1px');
  expect(style.boxShadow).toBe('none');
}

async function focusViaTabFrom(
  page: UiPage,
  anchorTestid: string | null,
  targetTestid: string,
  maxTabs = 8,
): Promise<void> {
  if (anchorTestid !== null) {
    await page.locator(`[data-testid="${anchorTestid}"]`).click();
  }
  for (let i = 0; i < maxTabs; i++) {
    await page.keyboard.press('Tab');
    if ((await page.locator(`[data-testid="${targetTestid}"]:focus`).count()) > 0) return;
  }
  throw new Error(
    `could not reach [data-testid="${targetTestid}"] via Tab from [data-testid="${anchorTestid}"] within ${maxTabs} presses`,
  );
}

test('every control in the pager toolbar row is one height, equal to --kira-control-h', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  const pageInputHeight = await page
    .locator('[data-testid="pager-page-input"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(pageInputHeight).toBeCloseTo(CONTROL_H, 0);

  for (const testid of ['pager-first', 'pager-prev', 'pager-next', 'pager-last']) {
    const height = await page
      .locator(`[data-testid="${testid}"]`)
      .boundingBox()
      .then((b) => b?.height ?? Number.NaN);
    expect(height).toBeCloseTo(CONTROL_H, 0);
  }

  const searchHeight = await page
    .locator('[data-testid="toolbar-search"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(searchHeight).toBeCloseTo(CONTROL_H, 0);
});

test('the .md control family in SettingsDialog is one height, equal to --kira-control-h-lg', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch();
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();

  const fontSizeInputHeight = await page
    .locator('[data-slot="input-group"]')
    .filter({ has: page.locator('[data-testid="settings-font-size"]') })
    .last()
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(fontSizeInputHeight).toBeCloseTo(CONTROL_H_LG, 0);

  const saveHeight = await page
    .locator('[data-testid="settings-save"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(saveHeight).toBeCloseTo(CONTROL_H_LG, 0);
});

test('the role layer changes no rendered control height at the default font size', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();

  const pInputHeight = await page
    .locator('[data-testid="pager-page-input"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(pInputHeight).toBeCloseTo(22, 0);

  const pIconbtnHeight = await page
    .locator('[data-testid="pager-first"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(pIconbtnHeight).toBeCloseTo(22, 0);

  const pDlgbtnHeight = await page
    .locator('[data-testid="settings-save"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(pDlgbtnHeight).toBeCloseTo(26, 0);

  const pChipHeight = await page
    .locator('[data-testid="grid-pk-chip"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(pChipHeight).toBeCloseTo(18, 0);
});

test('the view-head band and the toolbar beneath it report the same height (F2(c) closed)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  const viewHeadHeight = await page
    .locator('[data-testid="view-head"]')
    .filter({ has: page.locator('[data-testid="grid-target"]') })
    .last()
    .boundingBox()
    .then((b) => b?.height);
  expect(viewHeadHeight).toBeCloseTo(BAR_H, 0);

  const toolbarHeight = await page
    .locator('[data-testid="data-toolbar"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(toolbarHeight).toBeCloseTo(BAR_H, 0);
});

test('the HTTP request pane toggle sits at --kira-control-h (P117 A1)', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openHttpModeAndNewRequest(page);
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  const height = await page
    .locator('[data-testid="http-request-pane-params"]')
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(height).toBeCloseTo(CONTROL_H, 0);
});

test('the variables filter sits at --kira-control-h, and New environment never clips (P117 A2)', async ({
  relaunch,
}) => {
  const ENVIRONMENTS = [
    {
      id: 'env-1',
      name: 'Prod',
      file: 'prod.environment.yaml',
      sortOrder: 0,
      isActive: true,
      color: 'green',
      description: '',
    },
  ];
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: ENVIRONMENTS },
  ];
  const { window: page } = await relaunch({ control: CONTROL });
  await modeTab(page, 'api').click();
  await page.click('[data-testid="api-environments"]');
  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();

  const filterHeight = await page
    .locator('[data-slot="search-field"]')
    .filter({ has: page.locator('[data-testid="variables-filter"]') })
    .last()
    .boundingBox()
    .then((b) => b?.height ?? Number.NaN);
  expect(filterHeight).toBeCloseTo(CONTROL_H, 0);

  const newEnvBox = await page.locator('[data-testid="matrix-new-env"]').boundingBox();
  const viewBox = await page.locator('[data-testid="variables-matrix"]').boundingBox();
  if (newEnvBox === null || viewBox === null) {
    throw new Error('expected both boxes to be measurable');
  }
  expect(newEnvBox.x + newEnvBox.width).toBeLessThanOrEqual(viewBox.x + viewBox.width + 1);
});

test('the SQL filter input renders the reference 1px focus ring (P122)', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await page.click('[data-testid="filter-where-input"]');
  await expectFocusRing(
    page
      .locator('[data-slot="input-group"]')
      .filter({ has: page.locator('[data-testid="filter-where-input"]') })
      .last(),
  );
});

test('a stock Input renders the shared 1px focus ring, not the old halo (P122)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await page.click('[data-testid="pager-page-input"]');
  await expectFocusRing(page.locator('[data-testid="pager-page-input"]'));
});

test('the InputGroup default box renders the shared 1px focus ring, not the old halo (P122)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();

  await page.click('[data-testid="settings-font-size"]');
  await expectFocusRing(
    page
      .locator('[data-slot="input-group"]')
      .filter({ has: page.locator('[data-testid="settings-font-size"]') })
      .last(),
  );
});

test('a Button renders the shared 1px focus ring on keyboard focus, not the old halo (P122)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  await focusViaTabFrom(page, 'toolbar-add-row', 'toolbar-search');
  await expectFocusRing(page.locator('[data-testid="toolbar-search"]'));
});

test('a raw <button> with no outline utility renders the shared 1px focus ring (P122)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();

  // Reka UI's dialog auto-focus lands on the content itself, so the first Tab reaches the nav's
  // first button.
  await focusViaTabFrom(page, null, 'settings-section-Appearance');
  await expectFocusRing(page.locator('[data-testid="settings-section-Appearance"]'));
});

test('the page-size picker renders as one connected segmented row (P121 S23, P262)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  const items = [
    page.locator('[data-testid="page-size-10"]'),
    page.locator('[data-testid="page-size-100"]'),
    page.locator('[data-testid="page-size-1000"]'),
    page.locator('[data-testid="page-size-10000"]'),
  ];
  const radii = await Promise.all(items.map((item) => uiStyle(item, 'border-radius')));
  expect(radii[0]).toBe('4px 0px 0px 4px');
  expect(radii[1]).toBe('0px');
  expect(radii[2]).toBe('0px');
  expect(radii[3]).toBe('0px 4px 4px 0px');
  const [firstBox, secondBox] = await Promise.all([items[0].boundingBox(), items[1].boundingBox()]);
  if (!firstBox || !secondBox) throw new Error('expected both page-size chips to be measurable');
  expect(Math.abs(secondBox.x - (firstBox.x + firstBox.width))).toBeLessThanOrEqual(1);
});

const PANE_ITEMS = ['params', 'headers', 'body', 'settings'].map(
  (pane) => `[data-testid="http-request-pane-${pane}"]`,
);

test('the HTTP request pane toggle items are 22px tall (P121 S14)', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openHttpModeAndNewRequest(page);
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  for (const item of PANE_ITEMS) {
    expect((await page.locator(item).boundingBox())?.height).toBeCloseTo(CONTROL_H, 0);
  }
});

test('the HTTP request pane toggle items are rounded (P121 S14)', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { window: page } = await relaunch();
  await openHttpModeAndNewRequest(page);
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  for (const item of PANE_ITEMS) {
    expect(await uiStyle(page.locator(item), 'border-radius')).toBe('4px');
  }
});

test('the row-density ToggleGroup keeps a connected outline with 4px outer corners (P121 S4)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await page.click('[data-testid="open-settings"]');
  await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();

  const compact = page.locator('[data-testid="settings-appearance-rowDensity-compact"]');
  const comfortable = page.locator('[data-testid="settings-appearance-rowDensity-comfortable"]');

  const compactRadii = {
    tl: await uiStyle(compact, 'border-top-left-radius'),
    tr: await uiStyle(compact, 'border-top-right-radius'),
  };
  expect(compactRadii.tl).toBe('4px');
  expect(compactRadii.tr).toBe('0px');

  const comfortableRadii = {
    tl: await uiStyle(comfortable, 'border-top-left-radius'),
    tr: await uiStyle(comfortable, 'border-top-right-radius'),
  };
  expect(comfortableRadii.tl).toBe('0px');
  expect(comfortableRadii.tr).toBe('4px');

  expect(await uiStyle(comfortable, 'border-left-width')).toBe('0px');

  const selected = page.locator(
    '[data-testid^="settings-appearance-rowDensity-"][data-state="on"]',
  );
  await expect(selected).toHaveClass(/data-\[state=on\]:bg-select/);
  const box = await selected.boundingBox();
  expect(box?.height).toBeCloseTo(26, 0);
});

async function openTwoResultTabs(relaunch: Parameters<Parameters<typeof test>[2]>[0]['relaunch']) {
  const CONNECTION_ID = 'conn-p121-console';
  const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Console Sizing DB', 'blue');
  const CONSOLE_FIXTURE = orderItemsFixture(CONNECTION_ID);
  const CONSOLE_CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(connectionCreateArgs('Console Sizing DB', 'blue'), CONNECTION_SUMMARY),
    ...CONSOLE_FIXTURE.control,
  ];
  const CONSOLE_PORT: PortSnapshot[] = [
    ...CONSOLE_FIXTURE.port,
    executeSnap(CONNECTION_ID, ['SELECT 1 AS n'], [numberPage('n', '1')]),
    executeSnap(CONNECTION_ID, ['SELECT 2 AS n'], [numberPage('n', '2')]),
  ];

  const { window: page } = await relaunch({ control: CONSOLE_CONTROL, stream: CONSOLE_PORT });
  await connectAndExpand(page, 'Console Sizing DB', 'blue');
  await openConsoleFromMenu(page, ORDER_ITEMS_PATH);

  const consoleView = page.locator('[data-testid="console-view"]');
  await typeInto(consoleView, page, 'SELECT 1 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  await expect(consoleView.locator('[data-testid="console-result-tab"]')).toHaveCount(1);

  await typeInto(consoleView, page, '\nSELECT 2 AS n;');
  await page.click('[data-testid="console-run-statement"]');
  const resultTabs = consoleView.locator('[data-testid="console-result-tab"]');
  await expect(resultTabs).toHaveCount(2);

  return resultTabs;
}

test('console result tabs render at tab-strip size, 2px strip gap (P121 T4)', async ({
  relaunch,
}) => {
  const resultTabs = await openTwoResultTabs(relaunch);
  expect((await resultTabs.nth(0).boundingBox())?.height).toBeCloseTo(CONTROL_H_LG, 0);

  const [firstBox, secondBox] = await Promise.all([
    resultTabs.nth(0).boundingBox(),
    resultTabs.nth(1).boundingBox(),
  ]);
  if (!firstBox || !secondBox) throw new Error('expected both result tabs to be measurable');
  expect(secondBox.x - (firstBox.x + firstBox.width)).toBeCloseTo(2, 0);
});

test('console result tabs use the tab-strip type size (P121 T4)', { tag: '@web' }, async ({
  relaunch,
}) => {
  const resultTabs = await openTwoResultTabs(relaunch);
  expect(await uiStyle(resultTabs.nth(0), 'font-size')).toBe('12px');
});

test('the first document tab sits vertically centred in the tab-strip bar (P121 T1)', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  const bar = page.locator('[data-testid="tab-strip"]');
  const firstTab = page.locator('[data-testid="tab-strip-row"] [data-testid="tab"]').first();

  const [barBox, tabBox] = await Promise.all([bar.boundingBox(), firstTab.boundingBox()]);
  if (!barBox || !tabBox)
    throw new Error('expected both the bar and its first tab to be measurable');

  const barBottomInterior = barBox.y + barBox.height;
  const topGap = tabBox.y - barBox.y;
  const bottomGap = barBottomInterior - (tabBox.y + tabBox.height);
  expect(Math.abs(topGap - bottomGap)).toBeLessThanOrEqual(0.5);
});

function computedFontSize(el: UiLocator): Promise<number> {
  return uiStyle(el, 'font-size').then(Number.parseFloat);
}

test('the chrome type scale renders --kira-t-sm/md/lg on their assigned roles (P123)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: FIXTURE.port });
  await connectAndOpenGrid(page);

  const sm = await rootVar(page, '--kira-t-sm');
  const md = await rootVar(page, '--kira-t-md');
  const lg = await rootVar(page, '--kira-t-lg');
  expect(sm).toBeGreaterThan(0);
  expect(md).toBeGreaterThan(sm);
  expect(lg).toBeGreaterThan(md);

  const clearSize = await computedFontSize(
    page.getByRole('button', { name: 'Clear', exact: true }),
  );
  expect(clearSize).toBeCloseTo(md, 1);

  const tabSize = await computedFontSize(page.locator('[data-testid="tab"]').first());
  expect(tabSize).toBeCloseTo(md, 1);

  await page.click('[data-testid="open-settings"]');
  const settingsDialog = page.locator('[data-testid="settings-dialog"]');
  await expect(settingsDialog).toBeVisible();

  const labelSize = await computedFontSize(
    settingsDialog.getByText('Data font size', { exact: true }),
  );
  expect(labelSize).toBeCloseTo(md, 1);

  const titleSize = await computedFontSize(settingsDialog.locator('[data-slot="dialog-title"]'));
  expect(titleSize).toBeCloseTo(lg, 1);

  await page.click('[data-testid="settings-dialog-close"]');
  await expect(settingsDialog).toHaveCount(0);
});

test('the SQL grid still tracks Data font size after the chrome scale lands (P123)', {
  tag: '@web',
}, async ({ relaunch }) => {
  const savedSettings = {
    ...defaultSettings,
    appearance: { ...spaceDefaults.appearance, fontSize: 16 },
  };
  const { window: page } = await relaunch({
    control: [...CONTROL, { channel: IPC.settingsSet, response: savedSettings }],
    stream: FIXTURE.port,
  });
  await connectAndOpenGrid(page);

  await page.click('[data-testid="open-settings"]');
  const settingsDialog = page.locator('[data-testid="settings-dialog"]');
  await expect(settingsDialog).toBeVisible();

  await page.locator('[data-testid="settings-font-size"]').fill('16');
  await page.click('[data-testid="settings-save"]');
  await expect(settingsDialog).toHaveCount(0);

  const cellSize = await computedFontSize(
    page.locator(`${part('grid-cell')}:not(${part('grid-gutter')})`).first(),
  );
  expect(cellSize).toBeCloseTo(16, 0);

  const headerSize = await computedFontSize(page.locator(part('grid-header-column')).first());
  expect(headerSize).toBeCloseTo(15, 0);
});
