import { expect, test, type UiLocator, type UiPage } from './fixtures';
import { openCommitDetail } from './support/gitUiPortFixtures';

// The git detail pane and commit grid columns resize through one ResizeHandle: drag, arrows, Home,
// End, aria-valuenow.

const now = async (handle: UiLocator): Promise<number> =>
  Number(await handle.getAttribute('aria-valuenow'));

async function dragBy(page: UiPage, handle: UiLocator, dx: number): Promise<void> {
  const box = (await handle.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= 10; i++) await page.mouse.move(x + (dx * i) / 10, y);
  await page.mouse.up();
}

/** Home takes the minimum, End the maximum. */
async function expectBounds(page: UiPage, handle: UiLocator): Promise<void> {
  const bound = async (name: string) => Number(await handle.getAttribute(name));
  await page.keyboard.press('Home');
  await expect.poll(() => now(handle)).toBe(await bound('aria-valuemin'));
  await page.keyboard.press('End');
  await expect.poll(() => now(handle)).toBe(await bound('aria-valuemax'));
}

test('detail pane — drag, arrows, Home and End resize within bounds', async ({ relaunch }) => {
  const page = await openCommitDetail(relaunch);
  const handle = page.getByRole('separator', { name: 'Resize detail pane', exact: true });
  await expect(handle).toBeVisible();
  const start = await now(handle);

  await dragBy(page, handle, -60);
  await expect.poll(() => now(handle)).toBeGreaterThan(start + 40);
  const dragged = await now(handle);

  await handle.focus();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => now(handle)).toBeLessThan(dragged);
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => now(handle)).toBe(dragged);

  await expectBounds(page, handle);
});

test('commit grid columns — drag and arrows resize the graph column, Home and End hit the bounds', async ({
  relaunch,
}) => {
  const page = await openCommitDetail(relaunch);
  const handle = page.getByRole('separator', { name: 'Resize graph column', exact: true });
  await expect(handle).toBeVisible();
  const start = await now(handle);

  await dragBy(page, handle, 30);
  await expect.poll(() => now(handle)).toBeGreaterThan(start);
  const dragged = await now(handle);

  await handle.focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => now(handle)).toBeLessThan(dragged);
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => now(handle)).toBe(dragged);

  await expectBounds(page, handle);
});
