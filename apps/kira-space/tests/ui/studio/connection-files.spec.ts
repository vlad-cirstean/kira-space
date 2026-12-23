import type { ConnectionSummary } from '@shared/domain/connection';
import type { ConnectionConfigView, ConnectionFileDetail } from '@shared/domain/connectionConfig';
import { expectHighlighted, replaceCodeEditorText } from '@workbench/testing/ui/codeEditor';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { hueBand } from '../support/adeV2';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { connectionRow } from './support/tree';

// Contract connection-files and connection-files-removed-kind; backend halves dbflow
// TestConnectionConfigFile and TestConnectionRemovedKindFile.

const FILE = 'local.yaml';
const SCENARIO = 'connection-files';
const REMOVED_KIND_SCENARIO = 'connection-files-removed-kind';

const listed = () => contract<ConnectionSummary[]>(SCENARIO, 'ConnectionsService.List');
const edited = () => contract<ConnectionSummary[]>(SCENARIO, 'ConnectionsService.List#edited');
const goodView = () => contract<ConnectionConfigView>(SCENARIO, 'ConnectionConfigService.View');
const badView = () => contract<ConnectionConfigView>(SCENARIO, 'ConnectionConfigService.View#bad');

const GOOD_TEXT = 'name: Local\nkind: sqlite\ndatabase: /data/local.db\ncolor: blue\n';
const BAD_TEXT = 'name: Local (edited)\nkind: nope\ndatabase: /data/local.db\n';

function detail(over: Partial<ConnectionFileDetail> = {}): ConnectionFileDetail {
  return {
    file: FILE,
    id: listed()[0]?.id ?? '',
    path: '/kira/connections/local.yaml',
    text: GOOD_TEXT,
    hash: 'hash-1',
    problem: null,
    lastGood: false,
    editable: true,
    secrets: [],
    ...over,
  };
}

function boot(extra: ControlSnapshot[] = []): ControlSnapshot[] {
  return [
    { channel: IPC.connectionsList, response: listed() },
    { channel: IPC.connectionConfigView, response: goodView() },
    ...extra,
  ];
}

test('contract: the tree shows the file-backed connection with its color band', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: boot() });
  const row = await connectionRow(page, 'Local');
  await expect(row).toBeVisible();
  await expect(row).toHaveCSS('background-color', hueBand('blue').rest);
  await expect(row.locator('[data-testid="tree-connection-problem"]')).toHaveCount(0);
});

test('contract: a file edit repaints the row name and color', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: boot() });
  await expect(await connectionRow(page, 'Local')).toBeVisible();

  await emitWailsEvent(page, IPC.connectionsChanged, edited());
  const row = await connectionRow(page, edited()[0]?.name ?? '');
  await expect(row).toHaveCSS('background-color', hueBand('green').rest);
});

test('contract: a bad edit marks the row as unreadable and keeps the last valid name and color', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: listed() },
      { channel: IPC.connectionConfigView, response: goodView() },
      { channel: IPC.connectionConfigView, response: badView() },
    ],
  });
  const row = await connectionRow(page, 'Local');
  await expect(row).toBeVisible();
  await expect(row.locator('[data-testid="tree-connection-problem"]')).toHaveCount(0);

  await emitWailsEvent(page, IPC.connectionConfigChanged, null);
  const marker = row.locator('[data-testid="tree-connection-problem"]');
  await expect(marker).toBeVisible();
  await expect(marker).toContainText('Can’t be read');
  await expect(row).toHaveCSS('background-color', hueBand('blue').rest);
  await expect(await connectionRow(page, 'Local')).toBeVisible();
});

test('a file that never held a valid connection is listed and opens its dialog', async ({
  relaunch,
}) => {
  const broken: ConnectionConfigView = {
    ...goodView(),
    files: [
      {
        file: 'broken.yaml',
        id: '',
        name: '',
        problem: { line: 2, message: 'bad' },
        lastGood: false,
      },
    ],
  };
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [] },
      { channel: IPC.connectionConfigView, response: broken },
      {
        channel: IPC.connectionConfigFile,
        response: detail({
          file: 'broken.yaml',
          id: '',
          text: 'name: [\n',
          problem: { line: 2, message: 'bad' },
        }),
      },
    ],
  });
  const entry = page.locator('[data-testid="tree-connection-broken-broken.yaml"]');
  await expect(entry).toBeVisible();
  await expect(entry).toContainText('Can’t be read');
  await entry.click();
  await expect(page.locator('[data-testid="connection-file-dialog"]')).toBeVisible();
  await page.locator('[data-testid="connection-tab-yaml"]').click();
  await expect(page.locator('[data-testid="config-file-problem"]')).toContainText('Can’t be read');
});

test('contract: a file of a removed kind is listed as unreadable and no connection shows', async ({
  relaunch,
}) => {
  const view = contract<ConnectionConfigView>(
    REMOVED_KIND_SCENARIO,
    'ConnectionConfigService.View',
  );
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: [] },
      { channel: IPC.connectionConfigView, response: view },
    ],
  });
  const entry = page.locator(`[data-testid="tree-connection-broken-${view.files[0]?.file}"]`);
  await expect(entry).toBeVisible();
  await expect(entry).toContainText('Can’t be read');
  await expect(connectionRow(page)).toHaveCount(0);
});

test('a valid connection shows no notice on any tab', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: boot([{ channel: IPC.connectionConfigFile, response: detail() }]),
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  const dialog = page.locator('[data-testid="connection-file-dialog"]');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toHaveCount(0);
  await dialog.locator('[data-testid="connection-tab-yaml"]').click();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toHaveCount(0);
});

test('a file problem the form does not show stays visible on General', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: boot([
      {
        channel: IPC.connectionConfigFile,
        response: detail({ problem: { line: 2, message: 'kind must be valid' } }),
      },
      {
        channel: IPC.connectionConfigForm,
        response: contract('connection-form', 'form#read'),
      },
    ]),
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  const dialog = page.locator('[data-testid="connection-file-dialog"]');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toContainText(
    'Can’t be read',
  );
  await dialog.locator('[data-testid="config-file-problem-show-yaml"]').click();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toContainText(
    'Can’t be read',
  );
});

test('Edit file shows the file error and Save sends the text with its base hash', async ({
  relaunch,
}) => {
  const fixed = detail({ text: GOOD_TEXT.replace('Local', 'Local 2'), hash: 'hash-2' });
  const { window: page, control } = await relaunch({
    control: boot([
      {
        channel: IPC.connectionConfigFile,
        response: detail({
          text: BAD_TEXT,
          problem: { line: 2, message: 'kind must be valid' },
          lastGood: true,
        }),
      },
      { channel: IPC.connectionConfigSaveFile, response: fixed },
    ]),
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');

  const dialog = page.locator('[data-testid="connection-file-dialog"]');
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('[data-testid="connection-file-last-good"]')).toBeVisible();
  await dialog.locator('[data-testid="connection-tab-yaml"]').click();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toContainText(
    'Can’t be read',
  );
  await expectHighlighted(dialog.locator('[data-testid="connection-file-text"]'), 'yaml');

  await replaceCodeEditorText(
    page,
    dialog.locator('[data-testid="connection-file-text"]'),
    fixed.text,
  );
  await dialog.locator('[data-testid="connection-file-save"]').click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.connectionConfigSaveFile)?.args)
    .toEqual({ file: FILE, text: fixed.text, baseHash: 'hash-1' });
});

test('contract: a non-UTF-8 file opens read-only', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: boot([
      {
        channel: IPC.connectionConfigFile,
        response: contract<ConnectionFileDetail>(SCENARIO, 'ConnectionConfigService.File#nonUtf8'),
      },
    ]),
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  const dialog = page.locator('[data-testid="connection-file-dialog"]');
  await expect(dialog.locator('[data-testid="connection-file-read-only"]')).toBeVisible();
  await expect(dialog.locator('[data-testid="config-file-problem"]')).toBeVisible();
  await expect(dialog.locator('[data-testid="connection-tab-yaml"]')).toHaveCount(0);
  await expect(dialog.locator('[data-testid="connection-file-text"]')).toHaveCount(0);
});

test('the connection menu has no color or read-only item', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: boot() });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await expect(page.locator('[data-testid="menu-item-edit"]')).toBeVisible();
  await expect(page.locator('[data-testid="menu-item-color"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="menu-item-readonly"]')).toHaveCount(0);
});
