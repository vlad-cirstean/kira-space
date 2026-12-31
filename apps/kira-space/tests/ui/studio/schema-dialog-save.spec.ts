import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, part, settle, studioTest as test, type UiPage } from '../fixtures';
import { calls } from '../support/ipcCalls';
import { IPC } from '../support/ipcChannels';
import { connectFirst, createConnection } from './support/connect';
import { newConnectionControl, postgresCreateArgs } from './support/connectionArgs';
import { editorText } from './support/editorText';
import { orderItemsFixture, postgresConnectionSummary } from './support/postgresFixture';
import { openRowMenu } from './support/tree';

// The Schema (DDL) dialog's Save: one write while it is out, and a late answer still lands.

const CONNECTION_ID = 'conn-schema-save';
const DDL = 'CREATE TABLE t (id integer PRIMARY KEY);';
const control: ControlSnapshot[] = [
  ...newConnectionControl(
    postgresCreateArgs('Schema Save', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'Schema Save', 'green'),
  ),
  ...orderItemsFixture(CONNECTION_ID).control,
  {
    channel: IPC.schemaSet,
    args: { connectionId: CONNECTION_ID, ddl: DDL },
    response: { connectionId: CONNECTION_ID, ddl: DDL, updatedAt: '2026-01-01T00:00:00.000Z' },
    hold: true,
  },
];

async function openDialog(page: UiPage) {
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-schema"]');
  const dialog = page.locator('[data-testid="schema-dialog"]');
  await expect(dialog).toBeVisible();
  return dialog;
}

const saveButton = (page: UiPage) =>
  page
    .locator('[data-slot="dialog-footer"]')
    .getByRole('button')
    .filter({ hasText: /^Save$/ });

async function typeAndSave(page: UiPage) {
  const dialog = await openDialog(page);
  await dialog.locator(part('editor-lines')).click();
  await page.keyboard.type(DDL);
  await saveButton(page).click();
  return dialog;
}

test('Save is held while the write is out and closes the dialog when it lands', async ({
  relaunch,
}) => {
  const { window: page, control: ipc } = await relaunch({ control });
  await createConnection(page, 'postgres', 'Schema Save');
  await connectFirst(page);
  const dialog = await typeAndSave(page);

  await expect(saveButton(page)).toHaveAttribute('aria-busy', 'true');
  await expect(dialog).toBeVisible();

  ipc.release(IPC.schemaSet);
  await expect(dialog).toHaveCount(0);
  expect(calls(ipc, IPC.schemaSet)).toHaveLength(1);
});

test('a Save answered after the dialog closed still updates the document', async ({ relaunch }) => {
  const { window: page, control: ipc } = await relaunch({ control });
  await createConnection(page, 'postgres', 'Schema Save');
  await connectFirst(page);
  const dialog = await typeAndSave(page);

  await page.click('[data-testid="schema-dialog-close"]');
  await page.click('[data-testid="confirm-dialog-confirm"]');
  await expect(dialog).toHaveCount(0);

  ipc.release(IPC.schemaSet);
  await settle(page, 'the late answer must reach the query cache before the dialog reopens', 300);
  const again = await openDialog(page);
  await expect.poll(() => editorText(again)).toBe(DDL);
  await expect(again.locator('[data-testid="schema-save-error"]')).toHaveCount(0);
});

test('a press on the scrim closes an unchanged dialog, not a changed one', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control });
  await createConnection(page, 'postgres', 'Schema Save');
  await connectFirst(page);
  const dialog = await openDialog(page);
  await page.mouse.click(5, 5);
  await expect(dialog).toHaveCount(0);

  await openDialog(page);
  await dialog.locator(part('editor-lines')).click();
  await page.keyboard.type(DDL);
  await page.mouse.click(5, 5);
  await settle(page, 'a close would draw in the next frame');
  await expect(dialog).toBeVisible();
  await expect(page.locator('[data-testid="confirm-dialog"]')).toHaveCount(0);
});
