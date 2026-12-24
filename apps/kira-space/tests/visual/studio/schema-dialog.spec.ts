import type { Page } from '@playwright/test';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, look, part, studioTest as test } from '../../ui/fixtures';
import { connectFirst, createConnection } from '../../ui/studio/support/connect';
import { newConnectionControl, postgresCreateArgs } from '../../ui/studio/support/connectionArgs';
import {
  orderItemsFixture,
  postgresConnectionSummary,
} from '../../ui/studio/support/postgresFixture';
import { openRowMenu } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

// The Schema (DDL) editor at rest: a pixel baseline guards its layout.

const CONNECTION_ID = 'conn-visual-schema-dialog';
const CONNECTION_SUMMARY = postgresConnectionSummary(CONNECTION_ID, 'Visual Schema', 'green');

const CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(postgresCreateArgs('Visual Schema', 'green'), CONNECTION_SUMMARY),
  ...orderItemsFixture(CONNECTION_ID).control,
];

async function connectAndExpandPostgres(page: Page): Promise<void> {
  await createConnection(page, 'postgres', 'Visual Schema');

  await connectFirst(page);
}

test('Schema (DDL) editor at rest (P6)', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await connectAndExpandPostgres(page);

  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-schema"]');
  const dialog = page.locator('[data-testid="schema-dialog"]');
  await expect(dialog).toBeVisible();
  await expect(
    dialog.locator(`${part('editor')} ${part('editor-line-numbers')}`).first(),
  ).toBeAttached({
    timeout: 30_000,
  });

  await dialog.locator('[data-slot="field-description"]').first().click();
  await settleFonts(page);
  await look(page, 'schema-dialog.png', {
    mask: [dialog.locator('.monaco-scrollable-element > .scrollbar.vertical')],
  });
});
