import { DATA_OP } from '@shared/protocol/dataOps';
import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { expect, settle, studioTest as test, type UiPage } from '../fixtures';
import { mongoCreateArgs, newConnectionControl } from './support/connectionArgs';
import { acceptConfirm } from './support/dialogs';
import {
  mongoConnectionSummary,
  openWidgets,
  WIDGETS_IDS,
  WIDGETS_PATH,
  widgetsFixture,
} from './support/mongoFixture';
import { closeAllTabs } from './support/tabs';
import { findRow, openRowMenu } from './support/tree';

// Document writes: Save is held while one is out, a refusal keeps the editor, confirmed deletes do
// not queue behind each other, and a late answer after the tab closed is harmless.

const CONNECTION_ID = 'conn-doc-write';
const NAME = 'Mongo Write';
const FIXTURE = widgetsFixture(CONNECTION_ID);
const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    mongoCreateArgs(NAME),
    mongoConnectionSummary(CONNECTION_ID, NAME, 'green'),
  ),
  ...FIXTURE.control,
];
const INVALIDATE: PortSnapshot = {
  op: DATA_OP.invalidate,
  payload: { connectionId: CONNECTION_ID, path: WIDGETS_PATH },
  response: { kind: 'invalidate' },
};
const mutateOf = (ops: unknown[], reply: Partial<PortSnapshot>): PortSnapshot =>
  ({
    op: DATA_OP.mutate,
    payload: { connectionId: CONNECTION_ID, path: WIDGETS_PATH, ops },
    delayMs: 1500,
    ...reply,
  }) as PortSnapshot;
const INSERT = [{ kind: 'insert', values: { $document: '{\n  \n}' } }];
const OK: Partial<PortSnapshot> = { response: { kind: 'mutate', affectedRows: 1 } };
const REFUSED: Partial<PortSnapshot> = {
  error: { code: 'E_QUERY', message: 'the insert was refused' },
};

const port = (...mutates: PortSnapshot[]): PortSnapshot[] => [
  ...FIXTURE.port,
  INVALIDATE,
  ...mutates,
];
const mutations = async (stream: { ops(): Promise<{ op: string }[]> }) =>
  (await stream.ops()).filter((o) => o.op === DATA_OP.mutate);
const save = (page: UiPage) => page.locator('[data-testid="document-new-save"]');

async function startInsert(page: UiPage) {
  await openWidgets(page, NAME);
  await page.click('[data-testid="document-add"]');
  await save(page).click();
}

test('Save is held while the insert is out and the editor closes when it lands', async ({
  relaunch,
}) => {
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: port(mutateOf(INSERT, OK)),
  });
  await startInsert(page);
  await expect(save(page)).toHaveAttribute('aria-busy', 'true');
  await expect(page.locator('[data-testid="document-new"]')).toHaveCount(0, { timeout: 15_000 });
  expect(await mutations(stream)).toHaveLength(1);
});

test('a refused insert shows the engine text and keeps the editor', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: CONTROL,
    stream: port(mutateOf(INSERT, REFUSED)),
  });
  await startInsert(page);
  await expect(page.locator('[data-testid="document-view"]')).toContainText(
    'the insert was refused',
    { timeout: 15_000 },
  );
  await expect(page.locator('[data-testid="document-new"]')).toBeVisible();
  await expect(save(page)).toBeEnabled();
});

test('a second confirmed delete goes out while the first is out', async ({ relaunch }) => {
  const del = (id: string | null) => mutateOf([{ kind: 'delete', key: { _id: id } }], OK);
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: port(del(WIDGETS_IDS[0]), del(WIDGETS_IDS[1])),
  });
  await openWidgets(page, NAME);
  const remove = page.locator('[data-testid="document-delete"]');
  await remove.nth(0).click();
  await acceptConfirm(page);
  await remove.nth(1).click();
  await acceptConfirm(page);
  await expect.poll(async () => (await mutations(stream)).length).toBe(2);
});

test('a tab closed while its insert is out reopens clean', async ({ relaunch, consoleErrors }) => {
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: port(mutateOf(INSERT, OK)),
  });
  await startInsert(page);
  await closeAllTabs(page);
  await settle(page, 'the late answer must arrive with its tab gone', 2000);

  await (await findRow(page, WIDGETS_PATH)).dblclick();
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible();
  await expect(page.locator('[data-testid="document-new"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="document-add"]')).toBeEnabled();
  expect(await mutations(stream)).toHaveLength(1);
  expect(consoleErrors).toEqual([]);
});

test('an insert answered after its tab closed re-reads the other tab on the collection', async ({
  relaunch,
}) => {
  const { window: page, stream } = await relaunch({
    control: CONTROL,
    stream: port(mutateOf(INSERT, OK)),
  });
  const reads = async () => (await stream.ops()).filter((o) => o.op === DATA_OP.read).length;
  await openWidgets(page, NAME);
  await openRowMenu(page, WIDGETS_PATH);
  await page.click('[data-testid="menu-item-open-document-new-tab"]');
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);
  await page.click('[data-testid="document-add"]');
  await save(page).click();
  await page.locator('[data-testid="tab"][data-active="true"] [data-testid="tab-close"]').click();
  await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
  await expect(page.locator('[data-testid="document-row"]').first()).toBeVisible();
  const before = await reads();

  await expect.poll(reads, { timeout: 15_000 }).toBe(before + 1);
  expect(await mutations(stream)).toHaveLength(1);
});
