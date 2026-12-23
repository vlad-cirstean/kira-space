import { expect, listsTest as test } from './fixtures';

// The tree of the lists page: flattened rows, depth, expand and collapse by key, selection.

const rows = (id: string) => `[data-testid="${id}"] [data-testid="${id}-row"]`;
const row = (id: string, key: string) => `${rows(id)}[data-key="${key}"]`;

test('an open group lists its children below it, one level deeper', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(rows('gallery-tree'))).toHaveCount(6);
  await expect(page.locator(row('gallery-tree', 'src'))).toHaveAttribute('data-depth', '0');
  await expect(page.locator(row('gallery-tree', 'src/lib'))).toHaveAttribute('data-depth', '1');
  await expect(page.locator(row('gallery-tree', 'src'))).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator(row('gallery-tree', 'src/ui/a'))).toHaveCount(0);
});

test('a collapsed tree shows only its top rows', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(rows('gallery-tree-selected'))).toHaveCount(3);
  await expect(page.locator(row('gallery-tree-selected', 'docs'))).toHaveAttribute(
    'aria-expanded',
    'false',
  );
  await expect(page.locator(row('gallery-tree-selected', 'readme'))).not.toHaveAttribute(
    'aria-expanded',
    /.*/,
  );
});

test('the given row is selected and the others are not', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(row('gallery-tree-selected', 'readme'))).toHaveAttribute(
    'data-selected',
    'true',
  );
  await expect(page.locator(row('gallery-tree-selected', 'docs'))).toHaveAttribute(
    'data-selected',
    'false',
  );
});

test('a click selects a row', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row('gallery-tree', 'docs')).click();
  await expect(page.locator(row('gallery-tree', 'docs'))).toHaveAttribute('data-selected', 'true');
});

test('Right opens a collapsed group, Left closes it', async ({ kira }) => {
  const page = kira.window;
  await page.locator(row('gallery-tree', 'docs')).click();
  await page.keyboard.press('ArrowRight');
  await expect(page.locator(row('gallery-tree', 'docs'))).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator(row('gallery-tree', 'docs/a'))).toHaveCount(1);
  await page.keyboard.press('ArrowLeft');
  await expect(page.locator(row('gallery-tree', 'docs'))).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator(row('gallery-tree', 'docs/a'))).toHaveCount(0);
});

test('Right on an open group moves to its first child, Left on a child returns to the group', async ({
  kira,
}) => {
  const page = kira.window;
  await page.locator(row('gallery-tree', 'src')).click();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Space');
  await expect(page.locator(row('gallery-tree', 'src/lib'))).toHaveAttribute(
    'data-selected',
    'true',
  );
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('Space');
  await expect(page.locator(row('gallery-tree', 'src'))).toHaveAttribute('data-selected', 'true');
});

test('the compact tree opens two groups', async ({ kira }) => {
  const page = kira.window;
  await expect(page.locator(rows('gallery-tree-compact'))).toHaveCount(7);
});
