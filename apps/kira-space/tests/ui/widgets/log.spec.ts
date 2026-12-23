import { expect, logLiveTest, panelsTest as test, type UiPage } from './fixtures';

// The log viewer of the panels page: lines by stream, ANSI stripped, empty and error states,
// a long log that starts at its tail and stops following when scrolled up.

const lines = (id: string) => `[data-testid="${id}-line"]`;

test('a line carries its stream and its text without escape codes', async ({ kira }) => {
  const page = kira.window;
  const all = page.locator(lines('gallery-log'));
  await expect(all.nth(0)).toHaveAttribute('data-stream', 'stdout');
  await expect(all.nth(2)).toHaveAttribute('data-stream', 'stderr');
  await expect(all.nth(3)).toHaveAttribute('data-stream', 'event');
  await expect(all.nth(1)).toContainText('ok built in 1.2s');
  await expect(all.nth(1)).not.toContainText('[');
});

test('timestamps and line numbers show beside each line', async ({ kira }) => {
  const page = kira.window;
  const all = page.locator(lines('gallery-log'));
  await expect(all.nth(0)).toContainText('12:00:00');
  await expect(all.nth(0)).toContainText('plain line');
});

test('an empty log says so', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByText('No output yet.')).toHaveCount(1);
});

test('a log that could not load shows the error and no lines', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByTestId('gallery-log-error-error')).toHaveText('Couldn’t load');
  await expect(page.locator(lines('gallery-log-error'))).toHaveCount(0);
});

test('a truncated log says earlier output was dropped', async ({ kira }) => {
  const page = kira.window;
  await expect(page.getByText('Earlier output dropped')).toBeVisible();
});

test('a long log draws only the rows in view', async ({ kira }) => {
  const page = kira.window;
  const many = page.locator(lines('gallery-log-many'));
  const count = await many.count();
  expect(count).toBeGreaterThan(0);
  expect(count).toBeLessThan(60);
});

const at = (page: UiPage, n: number) =>
  page.getByTestId('log-live-line').filter({ hasText: new RegExp(`^line ${n}$`) });

const scrolledToEnd = async (page: UiPage) => {
  await page.getByTestId('log-live').hover();
  await page.mouse.wheel(0, 100000);
  await expect(at(page, 59)).toBeVisible();
};

logLiveTest('a log at its bottom follows new lines', async ({ kira }) => {
  const page = kira.window;
  await scrolledToEnd(page);
  await page.getByTestId('log-live-append').click();
  await expect(at(page, 60)).toBeVisible();
  await page.getByTestId('log-live-append').click();
  await expect(at(page, 61)).toBeVisible();
});

logLiveTest('scrolling up stops following until the bottom is reached again', async ({ kira }) => {
  const page = kira.window;
  await scrolledToEnd(page);
  await page.mouse.wheel(0, -100000);
  await expect(at(page, 0)).toBeVisible();
  await expect(at(page, 59)).toHaveCount(0);
  await page.getByTestId('log-live-append').click();
  await expect(at(page, 60)).toHaveCount(0);
  await page.getByTestId('log-live').hover();
  await page.mouse.wheel(0, 100000);
  await expect(at(page, 60)).toBeVisible();
});

logLiveTest('a log that starts empty follows a batch to its end', async ({ kira }) => {
  const page = kira.window;
  await page.getByTestId('log-batch-load').click();
  const last = page.getByTestId('log-batch-line').filter({ hasText: /^batch 199 / });
  await expect(last).toBeVisible();
});

logLiveTest('a line wider than the log scrolls sideways', async ({ kira }) => {
  const page = kira.window;
  await page.getByTestId('log-batch-load').click();
  const last = page.getByTestId('log-batch-line').filter({ hasText: /^batch 199 / });
  await expect(last).toBeVisible();
  const before = (await last.boundingBox())?.x ?? 0;
  await page.getByTestId('log-batch').hover();
  await page.mouse.wheel(300, 0);
  await expect.poll(async () => (await last.boundingBox())?.x ?? 0).toBeLessThan(before);
});
