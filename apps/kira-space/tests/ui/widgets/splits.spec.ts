import { expect, panelsTest as test, type UiPage } from './fixtures';

// The split panes of the panels page: initial sizes, the divider's drag and its clamps, the keys.

const id = (testid: string) => `[data-testid="${testid}"]`;

async function drag(page: UiPage, from: [number, number], dx: number, dy: number) {
  await page.mouse.move(from[0], from[1]);
  await page.mouse.down();
  await page.mouse.move(from[0] + dx / 2, from[1] + dy / 2);
  await page.mouse.move(from[0] + dx, from[1] + dy);
  await page.mouse.up();
}

test('the horizontal split gives its first pane the set width', async ({ kira }) => {
  const page = kira.window;
  const root = (await page.locator(id('gallery-split-h')).boundingBox())!;
  const second = (await page.getByText('Right').boundingBox())!;
  expect(second.x - root.x).toBeGreaterThan(160);
  expect(second.x - root.x).toBeLessThan(190);
});

test('the vertical split gives its first pane the set height', async ({ kira }) => {
  const page = kira.window;
  const root = (await page.locator(id('gallery-split-v')).boundingBox())!;
  const second = (await page.getByText('Bottom').boundingBox())!;
  expect(second.y - root.y).toBeGreaterThan(50);
  expect(second.y - root.y).toBeLessThan(80);
});

test('dragging the divider right widens the first pane', async ({ kira }) => {
  const page = kira.window;
  const root = (await page.locator(id('gallery-split-h')).boundingBox())!;
  const before = (await page.getByText('Right').boundingBox())!;
  await drag(page, [root.x + 161, root.y + 60], 60, 0);
  const after = (await page.getByText('Right').boundingBox())!;
  expect(Math.round(after.x - before.x)).toBe(60);
});

test('the first pane stops at its largest and smallest width', async ({ kira }) => {
  const page = kira.window;
  const root = (await page.locator(id('gallery-split-h')).boundingBox())!;
  const before = (await page.getByText('Right').boundingBox())!;
  await drag(page, [root.x + 161, root.y + 60], 250, 0);
  const wide = (await page.getByText('Right').boundingBox())!;
  expect(Math.round(wide.x - before.x)).toBe(140);
  await drag(page, [root.x + 301, root.y + 60], -400, 0);
  const narrow = (await page.getByText('Right').boundingBox())!;
  expect(Math.round(narrow.x - before.x)).toBe(-80);
});

test('dragging the vertical divider down grows the top pane', async ({ kira }) => {
  const page = kira.window;
  const root = (await page.locator(id('gallery-split-v')).boundingBox())!;
  const before = (await page.getByText('Bottom').boundingBox())!;
  await drag(page, [root.x + 100, root.y + 51], 0, 30);
  const after = (await page.getByText('Bottom').boundingBox())!;
  expect(Math.round(after.y - before.y)).toBe(30);
});

test('the divider is a focusable separator that Right and Left step', async ({ kira }) => {
  const page = kira.window;
  const before = (await page.getByText('Right').boundingBox())!;
  await page.getByRole('separator', { name: 'Left' }).focus();
  await page.keyboard.press('ArrowRight');
  const grown = (await page.getByText('Right').boundingBox())!;
  expect(grown.x).toBeGreaterThan(before.x);
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  const shrunk = (await page.getByText('Right').boundingBox())!;
  expect(shrunk.x).toBeLessThan(before.x);
});
