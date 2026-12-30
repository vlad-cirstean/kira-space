import { expect, scroll, panelsTest as test } from './fixtures';

// The tab strip and the tab list of the panels page.

const inStrip = (id: string, inner: string) => `[data-testid="${id}"] [data-testid="${inner}"]`;
const tab = (id: string) => `[data-testid="gallery-tab-strip"] [data-tab-id="${id}"]`;

test('the strip lists every tab with its title, pinned one first', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(inStrip('gallery-tab-strip', 'tab'))).toHaveCount(5);
  await expect(page.locator('[data-testid="gallery-tab-strip"] [data-pinned="false"]')).toHaveText([
    'main.rs',
    'scratch',
    'notes.md',
    'term',
  ]);
});

test('one tab is active and a preview tab says so', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(tab('a'))).toHaveAttribute('data-active', 'true');
  await expect(page.locator(tab('b'))).toHaveAttribute('data-active', 'false');
  await expect(page.locator(tab('b'))).toHaveAttribute('data-preview', 'true');
  await expect(page.locator(tab('a'))).toHaveAttribute('data-preview', 'false');
});

test('the pinned tab has no close button, the others do', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(inStrip('gallery-tab-strip', 'tab-close'))).toHaveCount(4);
  await expect(page.locator(tab('pin'))).toHaveAttribute('data-pinned', 'true');
});

test('a badge sits beside the title of the tab that has one', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(inStrip('gallery-tab-strip', 'tab-badge'))).toHaveCount(1);
  await expect(page.locator(`${tab('d')} [data-testid="tab-badge"]`)).toHaveCount(1);
});

test('a click activates a tab', async ({ kira }) => {
  const page = kira.window;
  await page.locator(tab('c')).click();
  await expect(page.locator(tab('c'))).toHaveAttribute('data-active', 'true');
  await expect(page.locator(tab('a'))).toHaveAttribute('data-active', 'false');
});

test('the close button removes its tab', async ({ kira }) => {
  const page = kira.window;
  await page.locator(`${tab('c')} [data-testid="tab-close"]`).click();
  await expect(page.locator(tab('c'))).toHaveCount(0);
  await expect(page.locator(inStrip('gallery-tab-strip', 'tab'))).toHaveCount(4);
});

test('a crowded strip opens at its active tab and scrolls sideways when the wheel turns', async ({
  kira,
}) => {
  const page = kira.window;
  const row = page.locator(inStrip('gallery-tab-strip-overflow', 'tab-strip-row'));
  const before = await scroll(row).read();
  expect(before.width).toBeGreaterThan(before.clientWidth);
  expect(before.left).toBeGreaterThan(0);
  await row.hover();
  await page.mouse.wheel(0, -200);
  // One turn moves the strip by the turned distance, once.
  await expect.poll(async () => (await scroll(row).read()).left).toBeCloseTo(before.left - 200, 0);
  await page.mouse.wheel(0, 2000);
  await expect.poll(async () => (await scroll(row).read()).left).toBeGreaterThan(before.left);
});

test('the tab list marks the chosen tab and refuses a disabled one', async ({ kira }) => {
  const page = kira.window;
  const tabs = page.getByTestId('gallery-tabs-tab');
  await expect(tabs).toHaveCount(3);
  await expect(tabs.nth(1)).toHaveAttribute('aria-selected', 'true');
  await expect(tabs.nth(2)).toBeDisabled();
  await tabs.nth(0).click();
  await expect(tabs.nth(0)).toHaveAttribute('aria-selected', 'true');
  await expect(tabs.nth(1)).toHaveAttribute('aria-selected', 'false');
});
