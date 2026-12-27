import type { ControlSnapshot } from '../../ipc/support/types';
import {
  test as bootTest,
  expect,
  studioTest as test,
  type UiLocator,
  type UiPage,
} from '../fixtures';
import { installFakeTimers } from '../support/clock';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { modeTab } from './support/apiMode';
import { connectAndExpand } from './support/connect';
import { newConnectionControl, postgresCreateArgs } from './support/connectionArgs';
import {
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

const CONNECTION_ID = 'conn-mode-switch';
const FIXTURE = orderItemsFixture(CONNECTION_ID);
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Mode DB', 'blue');

// MODE_ORDER cannot be imported across the web/node tsconfig boundary; the DOM is the source.
const KNOWN_MODES = ['automations', 'studio', 'api', 'docker'];
const KNOWN_NAMES: Record<string, string> = {
  studio: 'Studio',
  api: 'API',
  automations: 'Runs',
  docker: 'Docker',
};

function anyModeTab(page: UiPage, mode: string): UiLocator {
  return page.locator(`[data-testid="mode-tab"][data-mode="${mode}"]`);
}

async function renderedModes(page: UiPage): Promise<string[]> {
  const tabs = await page.locator('[data-testid="mode-tab"]').all();
  return Promise.all(tabs.map(async (e) => (await e.getAttribute('data-mode')) ?? ''));
}

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(postgresCreateArgs('Mode DB'), CONNECTION_SUMMARY),
  ...FIXTURE.control,
];

async function createAndConnect(
  page: import('@workbench/testing/ui/driver/api').UiPage,
): Promise<void> {
  await connectAndExpand(page, 'Mode DB');
}

test('mode switch — the mode tabs, an empty Http mode, and Studio state that survives the round trip', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: CONTROL });

  const rendered = await renderedModes(page);
  expect(rendered.filter((m) => KNOWN_MODES.includes(m))).toEqual(KNOWN_MODES);
  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'true');
  await expect(modeTab(page, 'api')).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('[data-testid="project-panel"]')).toContainText('Connections');

  await createAndConnect(page);
  const orderItemsRow = await findRow(page, ORDER_ITEMS_PATH);
  await orderItemsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await page.click('[data-testid="page-size-1000"]');
  await expect(page.locator('[data-testid="page-size-1000"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  const studioTab = page.locator('[data-testid="tab"]');
  await expect(studioTab).toHaveCount(1);
  const studioTabId = await studioTab.getAttribute('data-tab-id');

  // The 1s-debounced tabsSave for the page-size change must land before the baseline.
  await expect
    .poll(() =>
      control
        .log()
        .some(
          (entry) =>
            entry.channel === IPC.tabsSave &&
            (entry.args as { tabs: { state: { pageSize?: number } }[] }).tabs.some(
              (t) => t.state.pageSize === 1000,
            ),
        ),
    )
    .toBe(true);

  const panelWidthBefore = (await page.locator('[data-testid="project-panel"]').boundingBox())
    ?.width;
  const tabsSaveCallsBeforeSwitch = control
    .log()
    .filter((entry) => entry.channel === IPC.tabsSave).length;

  await modeTab(page, 'api').click();
  await expect(modeTab(page, 'api')).toHaveAttribute('aria-pressed', 'true');
  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'false');
  await expect(page.locator('[data-testid="tab-strip-empty"]')).toBeVisible();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="api-start"]')).toBeVisible();
  await expect(page.locator('[data-testid="project-panel"]')).not.toContainText('Connections');
  await expect(page.locator('[data-testid="project-panel"]')).toContainText('Collections');

  const tabsSaveCallsAfterSwitch = control
    .log()
    .filter((entry) => entry.channel === IPC.tabsSave).length;
  expect(tabsSaveCallsAfterSwitch).toBe(tabsSaveCallsBeforeSwitch);

  await modeTab(page, 'studio').click();
  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'true');
  const restoredTab = page.locator('[data-testid="tab"]');
  await expect(restoredTab).toHaveCount(1);
  await expect(restoredTab).toHaveAttribute('data-tab-id', studioTabId ?? '');
  await expect(restoredTab).toHaveAttribute('data-active', 'true');
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await expect(page.locator('[data-testid="page-size-1000"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  const panelWidthAfter = (await page.locator('[data-testid="project-panel"]').boundingBox())
    ?.width;
  expect(panelWidthAfter).toBe(panelWidthBefore);

  // No real Wails window dispatches ⌘B, so click the status bar toggle (same toggleProjectPanel()).
  await page.click('[data-testid="toggle-project-panel"]');
  await expect(page.locator('[data-testid="project-panel"]')).toHaveCount(0);
  await page.click('[data-testid="toggle-project-panel"]');
  await expect(page.locator('[data-testid="project-panel"]')).toBeVisible();

  await modeTab(page, 'api').click();
  await page.click('[data-testid="toggle-project-panel"]');
  await expect(page.locator('[data-testid="project-panel"]')).toHaveCount(0);
  await page.click('[data-testid="toggle-project-panel"]');
  await expect(page.locator('[data-testid="project-panel"]')).toBeVisible();
  await expect(page.locator('[data-testid="project-panel"]')).toContainText('Collections');
});

bootTest(
  'a window boots into whatever mode windowsEnsure answers with (P22 D12)',
  async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.windowsEnsure, response: { mode: 'api' } }],
    });

    await expect(modeTab(page, 'api')).toHaveAttribute('aria-pressed', 'true');
    await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'false');
    await expect(page.locator('[data-testid="api-start"]')).toBeVisible();
  },
);

test('a window-close flush saves pending tab state at once, then acks (P168 Part 13 F21)', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: [...CONTROL, { channel: IPC.windowFlushed, response: null }],
  });
  await createAndConnect(page);
  await (await findRow(page, ORDER_ITEMS_PATH)).dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
  await page.click('[data-testid="page-size-1000"]');
  await expect(page.locator('[data-testid="page-size-1000"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );

  // The page-size save lands before the ack; the debounce may fire first, so no exact count.
  await emitWailsEvent(page, IPC.windowFlushBeforeClose, {});
  await expect.poll(() => control.log().some((e) => e.channel === IPC.windowFlushed)).toBe(true);
  const log = control.log();
  const ackAt = log.findIndex((e) => e.channel === IPC.windowFlushed);
  const saveAt = log.findIndex(
    (e, i) =>
      i < ackAt &&
      e.channel === IPC.tabsSave &&
      (e.args as { tabs: { state: { pageSize?: number } }[] }).tabs.some(
        (t) => t.state.pageSize === 1000,
      ),
  );
  expect(saveAt).toBeGreaterThanOrEqual(0);
});

bootTest(
  'switching mode reaches windowsSetMode eventually, never synchronously (P22 D12/F20)',
  async ({ relaunch }) => {
    const MODE_WRITE_DEBOUNCE_MS = 150;
    const { window: page, control } = await relaunch({ control: [] });
    await installFakeTimers(page); // support/clock.ts — after boot, never before

    const setModeCalls = () => control.log().filter((e) => e.channel === IPC.windowsSetMode);

    await modeTab(page, 'api').click();
    expect(setModeCalls()).toHaveLength(0);
    await page.clock.runFor(MODE_WRITE_DEBOUNCE_MS - 1);
    expect(setModeCalls()).toHaveLength(0);
    await page.clock.runFor(2);
    await expect.poll(() => setModeCalls().length).toBe(1);
    expect(setModeCalls()[0]?.args).toMatchObject({ mode: 'api' });

    // Switching again before the debounce fires collapses to the latest value, like patchLayout.
    await modeTab(page, 'studio').click();
    await modeTab(page, 'api').click();
    await page.clock.runFor(MODE_WRITE_DEBOUNCE_MS + 1);
    await expect.poll(() => setModeCalls().length).toBe(2);
    expect(setModeCalls()[1]?.args).toMatchObject({ mode: 'api' });
  },
);

test('every mode tab is icon-only, named, with a tooltip', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: [] });

  const modes = await renderedModes(page);
  expect(modes.length).toBeGreaterThanOrEqual(KNOWN_MODES.length);
  for (const mode of modes) {
    const tab = anyModeTab(page, mode);
    expect((await tab.innerText()).trim()).toBe('');
    await expect(tab).toHaveAccessibleName(/\S/);
    const expected = KNOWN_NAMES[mode];
    if (expected) await expect(tab).toHaveAccessibleName(expected);
  }

  await modeTab(page, 'automations').hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText('Runs');
  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'true');
  await expect(modeTab(page, 'studio')).toHaveAttribute('aria-pressed', 'true');
});

test('a mode tab’s icon is 16px and centred in its tab', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: [] });
  for (const mode of await renderedModes(page)) {
    const tab = anyModeTab(page, mode);
    const [outer, icon] = await Promise.all([
      tab.boundingBox(),
      tab.locator('[data-testid="mode-tab-icon"]').boundingBox(),
    ]);
    if (!outer || !icon) throw new Error(`mode tab "${mode}" has no icon box`);
    expect([icon.width, icon.height]).toEqual([16, 16]);
    expect(Math.abs(icon.x + icon.width / 2 - (outer.x + outer.width / 2))).toBeLessThanOrEqual(
      0.5,
    );
    expect(Math.abs(icon.y + icon.height / 2 - (outer.y + outer.height / 2))).toBeLessThanOrEqual(
      0.5,
    );
  }
});
