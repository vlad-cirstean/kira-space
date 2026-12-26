import { dispatchDomEvent, expect, style, test, type UiLocator, type UiPage } from './fixtures';
import { openCommitDetail } from './support/gitUiPortFixtures';

const diffTabs = (p: UiPage) =>
  p.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"][data-tab-kind="repo-diff"]');

async function fileTreeRows(relaunch: Parameters<typeof openCommitDetail>[0]) {
  const page = await openCommitDetail(relaunch);
  const rows = page.locator('[data-testid="file-tree"] [data-testid="file-tree-row"]');
  const fileRow = rows.filter({ hasText: 'example.ts' });
  await expect(fileRow).toBeVisible();
  return { page, rows, fileRow };
}

test('a single click opens one preview diff tab', async ({ relaunch }) => {
  const { page, fileRow } = await fileTreeRows(relaunch);
  await expect(diffTabs(page)).toHaveCount(0);

  await fileRow.click();
  await expect(diffTabs(page)).toHaveCount(1);
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'true');
});

test('a double click on a preview tab keeps it open', async ({ relaunch }) => {
  const { page, fileRow } = await fileTreeRows(relaunch);
  await fileRow.click();
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'true');

  await diffTabs(page).dblclick();
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'false');
});

test('a double click event opens a pinned diff tab', { tag: '@web' }, async ({ relaunch }) => {
  const { page, fileRow } = await fileTreeRows(relaunch);

  // Space switches to the diff tab on the first open, so dispatch the dblclick alone.
  await dispatchDomEvent(fileRow, 'dblclick');
  await expect(diffTabs(page)).toHaveCount(1);
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'false');
});

test('a double click on a tree row pins its diff tab', { tag: '@desktop' }, async ({
  relaunch,
}) => {
  const { page, fileRow } = await fileTreeRows(relaunch);
  await fileRow.click();
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'true');
  await page.locator('[data-testid="tab"][data-tab-kind="repo-graph"]').click();

  await fileRow.dblclick();
  await expect(diffTabs(page)).toHaveCount(1);
  await expect(diffTabs(page)).toHaveAttribute('data-preview', 'false');
});

test('the status letter is smaller than its row', async ({ relaunch }) => {
  const { fileRow } = await fileTreeRows(relaunch);

  const fontSize = async (of: UiLocator) => Number.parseFloat(await style(of, 'font-size'));
  const status = await fontSize(fileRow.locator('[data-testid="file-tree-status"]'));
  const row = await fontSize(fileRow.locator('[data-testid="file-tree-name"]'));
  expect(status).toBeLessThan(row);
});
