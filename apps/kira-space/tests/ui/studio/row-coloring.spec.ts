import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { style } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot } from '../../ipc/support/types';
import { defaultSettings, defaultSettings as spaceDefaults } from '../../support/appConstants';
import { studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { connectAndExpand } from './support/connect';
import { postgresCreateArgs } from './support/connectionArgs';
import { gridCell as gridCellAt } from './support/grid';
import {
  BIG_ROWS_PATH,
  bigRowsFixture,
  postgresConnectionSummary,
} from './support/postgresFixture';
import { findRow } from './support/tree';

const CONNECTION_ID = 'conn-row-coloring';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Row Coloring DB', 'blue');
const FIXTURE = bigRowsFixture(CONNECTION_ID);

const NUMBER_COLOR = 'rgb(180, 199, 158)'; // --kira-syntax-number, #b4c79e
const PLAIN_COLOR = 'rgb(212, 212, 216)'; // --kira-fg, #d4d4d8

const CONNECTION_CREATE_SNAPSHOT: ControlSnapshot = {
  channel: IPC.connectionsCreate,
  args: postgresCreateArgs('Row Coloring DB'),
  response: CONNECTION_SUMMARY,
};

async function connectAndOpenBigRows(page: UiPage): Promise<void> {
  await connectAndExpand(page, 'Row Coloring DB');
  const bigRowsRow = await findRow(page, BIG_ROWS_PATH);
  await bigRowsRow.dblclick();
  await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
}

function gridCell(page: UiPage, column: string) {
  return gridCellAt(page, 0, column);
}

async function computedColor(page: UiPage, column: string): Promise<string> {
  return style(gridCell(page, column), 'color');
}

async function inlineColor(page: UiPage, column: string): Promise<string> {
  return gridCell(page, column).evaluate((el) => (el as HTMLElement).style.color);
}

test('colouring on (default boot) — a number column is coloured, a text column is not', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [CONNECTION_CREATE_SNAPSHOT, ...FIXTURE.control],
    stream: FIXTURE.port,
  });
  await connectAndOpenBigRows(page);
  await expect.poll(() => computedColor(page, 'id')).toBe(NUMBER_COLOR);
  await expect.poll(() => computedColor(page, 'hash')).toBe(PLAIN_COLOR);
});

test('colouring off at boot — both columns plain, no inline colour at all', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      CONNECTION_CREATE_SNAPSHOT,
      ...FIXTURE.control,
      {
        channel: IPC.settingsGetAll,
        response: {
          ...defaultSettings,
          appearance: { ...spaceDefaults.appearance, rowColoring: false },
        },
      },
    ],
    stream: FIXTURE.port,
  });
  await connectAndOpenBigRows(page);
  await expect.poll(() => computedColor(page, 'id')).toBe(PLAIN_COLOR);
  expect(await computedColor(page, 'hash')).toBe(PLAIN_COLOR);
  expect(await inlineColor(page, 'id')).toBe('');
  expect(await inlineColor(page, 'hash')).toBe('');
});

test('saving the toggle repaints the open grid', async ({ relaunch }) => {
  // Supply its own settingsSet snapshot: mockRuntime's wildcard echoes defaults and patchSettings
  // would revert the flag.
  const flippedSettings = {
    ...defaultSettings,
    appearance: { ...spaceDefaults.appearance, rowColoring: false },
  };
  const { window: page } = await relaunch({
    control: [
      CONNECTION_CREATE_SNAPSHOT,
      ...FIXTURE.control,
      { channel: IPC.settingsSet, response: flippedSettings },
    ],
    stream: FIXTURE.port,
  });
  await connectAndOpenBigRows(page);
  await expect.poll(() => computedColor(page, 'id')).toBe(NUMBER_COLOR);

  await page.click('[data-testid="open-settings"]');
  await page.click('[data-testid="settings-row-coloring"]');
  await page.click('[data-testid="settings-save"]');
  await expect(page.locator('[data-testid="settings-save"]')).toHaveCount(0);

  await expect.poll(() => computedColor(page, 'id')).toBe(PLAIN_COLOR);
  expect(await inlineColor(page, 'id')).toBe('');
});
