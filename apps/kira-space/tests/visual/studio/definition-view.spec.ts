import { expect, look, part, studioTest as test } from '../../ui/fixtures';
import { connectPostgres, ITEMS_CONTROL, ITEMS_PORT } from '../../ui/studio/support/copyScenarios';
import { ORDER_ITEMS_PATH } from '../../ui/studio/support/postgresFixture';
import { openRowMenu } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

test('definition structure and source', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: ITEMS_CONTROL, stream: ITEMS_PORT });
  await connectPostgres(page);
  await openRowMenu(page, ORDER_ITEMS_PATH);
  await page.click('[data-testid="menu-item-open-definition"]');
  const view = page.locator('[data-testid="definition-view"]');
  await expect(view.locator('[data-testid="definition-columns"]')).toBeVisible({ timeout: 15_000 });

  await settleFonts(page);
  await look(page, 'definition-structure.png', { picture: false });

  await view.locator('[data-testid="definition-pane-source"]').click();
  await expect(view.locator(part('editor-lines'))).toContainText('CREATE TABLE');
  await settleFonts(page);
  await look(page, 'definition-source.png', { picture: false });
});
