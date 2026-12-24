import { defaultSettings, defaultSettings as spaceDefaults } from '../../support/appConstants';
import { expect, studioTest as test, type UiPage } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { postgresConnectionSummary } from './support/postgresFixture';
import { openSettings } from './support/settings';

// A live settings change is observable through the height of a project tree row.
const CONNECTIONS = {
  channel: IPC.connectionsList,
  response: [postgresConnectionSummary('conn-density', 'Density DB', 'blue')],
};

function dialog(page: UiPage) {
  return page.locator('[data-testid="settings-dialog"]');
}

function densityButton(page: UiPage, density: 'compact' | 'comfortable') {
  return dialog(page).locator(`[data-testid="settings-appearance-rowDensity-${density}"]`);
}

async function rowHeight(page: UiPage): Promise<number> {
  const box = await page.locator('[data-testid="tree-row"]').first().boundingBox();
  return Math.round(box?.height ?? 0);
}

function settingsSetCalls(control: { log(): { channel: string; args: unknown }[] }) {
  return control.log().filter((e) => e.channel === IPC.settingsSet);
}

test('staged changes reach nothing until Save', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: [CONNECTIONS] });
  await openSettings(page);

  await densityButton(page, 'compact').click();
  await page.click('[data-testid="settings-word-wrap"]');
  await page.click('[data-testid="settings-row-coloring"]');

  expect(settingsSetCalls(control)).toHaveLength(0);
  expect(await rowHeight(page)).toBe(28);
});

test('Save commits once, carrying only the leaves that changed', async ({ relaunch }) => {
  const flipped = {
    ...defaultSettings,
    appearance: { ...spaceDefaults.appearance, rowDensity: 'compact' as const, wordWrap: false },
  };
  const { window: page, control } = await relaunch({
    control: [CONNECTIONS, { channel: IPC.settingsSet, response: flipped }],
  });
  await openSettings(page);

  await densityButton(page, 'compact').click();
  await page.click('[data-testid="settings-word-wrap"]');
  await page.click('[data-testid="settings-save"]');

  await expect(dialog(page)).toHaveCount(0);
  // The backend pushes the merged settings after every write (bridge/settings.go).
  await emitWailsEvent(page, IPC.settingsChanged, flipped);
  const calls = settingsSetCalls(control);
  expect(calls).toHaveLength(1);
  expect(calls[0].args).toEqual({
    patch: { appearance: { rowDensity: 'compact', wordWrap: false } },
  });
  expect(await rowHeight(page)).toBe(22);
});

test('Cancel and Escape both discard the draft', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({ control: [CONNECTIONS] });

  await openSettings(page);
  await densityButton(page, 'compact').click();
  await page.click('[data-testid="settings-cancel"]');
  await expect(dialog(page)).toHaveCount(0);
  expect(settingsSetCalls(control)).toHaveLength(0);
  expect(await rowHeight(page)).toBe(28);

  await openSettings(page);
  await densityButton(page, 'compact').click();
  await page.keyboard.press('Escape');
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog(page)).toHaveCount(0);
  expect(settingsSetCalls(control)).toHaveLength(0);
  expect(await rowHeight(page)).toBe(28);

  await openSettings(page);
  await expect(densityButton(page, 'comfortable')).toHaveAttribute('aria-pressed', 'true');
  await densityButton(page, 'compact').click();
  await page.click('[data-testid="settings-cancel"]');
});

test('a per-setting reset stages only that leaf', async ({ relaunch }) => {
  const nonDefault = {
    ...defaultSettings,
    appearance: { ...spaceDefaults.appearance, rowDensity: 'compact' as const, wordWrap: false },
    cache: { l2BudgetMb: 512 },
    advanced: { ...defaultSettings.advanced, opLogRetentionDays: 7, gitLogLevel: 'info' },
  };
  const { window: page, control } = await relaunch({
    control: [{ channel: IPC.settingsGetAll, response: nonDefault }],
  });

  await openSettings(page);
  await page.click('[data-testid="settings-reset-appearance-rowDensity"]');

  await expect(densityButton(page, 'comfortable')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('[data-testid="settings-word-wrap"]')).not.toBeChecked();
  expect(settingsSetCalls(control)).toHaveLength(0);

  await page.click('[data-testid="settings-save"]');
  await expect(dialog(page)).toHaveCount(0);
  const calls = settingsSetCalls(control);
  expect(calls).toHaveLength(1);
  expect(calls[0].args).toEqual({
    patch: { appearance: { rowDensity: 'comfortable' } },
  });
});

test('a leaf reset button is disabled once the draft matches the default', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openSettings(page);

  const reset = page.locator('[data-testid="settings-reset-appearance-rowDensity"]');
  await expect(reset).toBeDisabled(); // fixture already at the default (comfortable)

  await densityButton(page, 'compact').click();
  await expect(reset).toBeEnabled();

  await reset.click();
  await expect(reset).toBeDisabled();
  await expect(densityButton(page, 'comfortable')).toHaveAttribute('aria-pressed', 'true');
});

test('a rejected Save leaves the live value alone and shows the error', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [
      CONNECTIONS,
      {
        channel: IPC.settingsSet,
        error: { code: 'E_QUERY', message: 'settings write failed' },
      },
    ],
  });
  await openSettings(page);

  await densityButton(page, 'compact').click();
  await page.click('[data-testid="settings-save"]');

  await expect(dialog(page).locator('[data-testid="settings-save-error"]')).toContainText(
    'settings write failed',
  );
  await expect(dialog(page)).toBeVisible(); // stays open on a rejection
  expect(settingsSetCalls(control)).toHaveLength(1);
  // No live change from an unconfirmed patch, in this window or any other.
  expect(await rowHeight(page)).toBe(28);
});

test('an out-of-range value blocks Save until corrected', async ({ relaunch }) => {
  const { window: page, control } = await relaunch();
  await openSettings(page);
  await page.click('[data-testid="settings-section-Cache"]');

  await page.fill('[data-testid="settings-cache-budget"]', '5000');
  await expect(page.locator('[data-testid="settings-save"]')).toBeDisabled();
  await expect(page.locator('[data-testid="settings-cache-budget-error"]')).toBeVisible();
  expect(settingsSetCalls(control)).toHaveLength(0);

  await page.fill('[data-testid="settings-cache-budget"]', '128');
  await expect(page.locator('[data-testid="settings-save"]')).toBeEnabled();
  await expect(page.locator('[data-testid="settings-cache-budget-error"]')).toHaveCount(0);
});

test('the font-family select is 26px, matching its own row (D6)', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openSettings(page);

  const height = await page
    .locator('[data-testid="settings-font-family"]')
    .boundingBox()
    .then((b) => Math.round(b?.height ?? Number.NaN));
  expect(height).toBe(26);
});

test('the Api section round-trips a single changed leaf through Save', async ({ relaunch }) => {
  const { window: page, control } = await relaunch();
  await openSettings(page);
  await page.click('[data-testid="settings-section-Api"]');

  await page.fill('[data-testid="settings-api-maxResponseMb"]', '10');
  await page.click('[data-testid="settings-save"]');

  await expect(dialog(page)).toHaveCount(0);
  const calls = settingsSetCalls(control);
  expect(calls).toHaveLength(1);
  expect(calls[0].args).toEqual({ patch: { api: { maxResponseMb: 10 } } });
});

test('a cleared numeric field blocks Save instead of writing 0', async ({ relaunch }) => {
  const { window: page, control } = await relaunch();
  await openSettings(page);
  await page.click('[data-testid="settings-section-Api"]');

  await page.fill('[data-testid="settings-api-maxResponseMb"]', '');
  await expect(page.locator('[data-testid="settings-api-maxResponseMb-error"]')).toHaveText(
    'Enter a whole number.',
  );
  await expect(page.locator('[data-testid="settings-save"]')).toBeDisabled();
  expect(settingsSetCalls(control)).toHaveLength(0);

  await page.fill('[data-testid="settings-api-maxResponseMb"]', '1.5');
  await expect(page.locator('[data-testid="settings-api-maxResponseMb-error"]')).toHaveText(
    'Enter a whole number.',
  );
});

test('the log-level choice shows its real value on open (P117 S2)', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await openSettings(page);

  await page.click('[data-testid="settings-section-Advanced"]');
  await expect(page.locator('[data-testid="settings-git-log-level-info"]')).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
