import { expect, studioTest as test, type UiPage } from '../fixtures';
import { tokenRgb } from '../support/twoDrivers';
import { openProofWindow, proofControl, threeSteps } from './support/proof';

// The proof window grids draw cell and row lines in --kira-grid-line; rendering only.

const result = (page: UiPage) => page.locator('[data-testid="proof-step-result"]');
const openTab = (page: UiPage, title: string) =>
  page.locator('[data-testid="tab"]', { hasText: title }).click();

async function open(page: UiPage, baseUrl: string, tab: string): Promise<void> {
  await openProofWindow(page, baseUrl);
  await openTab(page, tab);
  await expect(result(page)).toBeVisible();
}

// GPUI draws a line as the element's own border, the web mostly as a pseudo line.
const line = () => tokenRgb('--kira-grid-line');

test('table cells draw grid lines in the grid line colour', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await open(page, uiServer.url, '#1 Orders before');
  const cell = result(page).locator('[data-testid="console-result-cell"]').first();
  await expect(cell).toBeVisible();
  await expect(cell).toHaveCSS('border-bottom-color', line());
  await expect(cell).toHaveCSS('border-right-color', line());
  const header = result(page).locator('[data-testid="console-result-header-cell"]').first();
  await expect(header).toHaveCSS('border-right-color', line());
});

test('key-value rows are ruled in the grid line colour', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await open(page, uiServer.url, '#3 Stats');
  const rows = result(page).locator('[data-testid="console-result-kv-row"]');
  await expect(rows.first()).toBeVisible();
  for (const row of await rows.all()) {
    await expect(row).toHaveCSS('border-bottom-width', '1px');
    await expect(row).toHaveCSS('border-bottom-color', line());
  }
  const field = rows.first().locator('[data-testid="record-cell"]').first();
  await expect(field).toHaveCSS('border-right-width', '1px');
  await expect(field).toHaveCSS('border-right-color', line());
});

test('document rows are ruled in the grid line colour', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({ control: proofControl(threeSteps()) });
  await open(page, uiServer.url, '#2 Doc hit');
  const rows = result(page).locator('[data-testid="console-result-doc-row"]');
  await expect(rows.first()).toBeVisible();
  for (const row of await rows.all()) {
    await expect(row).toHaveCSS('border-bottom-width', '1px');
    await expect(row).toHaveCSS('border-bottom-color', line());
  }
});
