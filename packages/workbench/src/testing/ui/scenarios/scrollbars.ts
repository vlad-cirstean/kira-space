import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { scroll } from '@workbench/testing/ui/driver/ops';
import type { ScenarioFixtures, ScenarioTest } from './env';

// Scrollbar thumbs show only while the pointer is inside the scroller, no backend half. The
// scrollers are the app's own: the data grid `openGrid` gets to, and the nested pair `nested`
// names.

// A thumb is a mark that exists only while it is drawn.
const thumbs = (page: UiPage, axis: 'x' | 'y') => page.getByTestId(`grid-scrollbar-${axis}`);

async function gridShows(page: UiPage, count: number): Promise<void> {
  await expect(thumbs(page, 'y')).toHaveCount(count);
  await expect(thumbs(page, 'x')).toHaveCount(count);
}

async function gridKeepsItsGutter(page: UiPage): Promise<void> {
  const viewport = page.getByTestId('grid-viewport');
  const size = () =>
    scroll(viewport)
      .read()
      .then((s) => [s.clientWidth, s.clientHeight]);
  await page.mouse.move(5, 5);
  await gridShows(page, 0);
  const idle = await size();

  await viewport.hover();
  await gridShows(page, 1);
  expect(await size()).toEqual(idle);

  await page.mouse.move(5, 5);
  await gridShows(page, 0);
}

async function gridKeepsADraggedThumb(page: UiPage): Promise<void> {
  const viewport = page.getByTestId('grid-viewport');
  await viewport.hover();
  await expect(thumbs(page, 'y')).toBeVisible();

  const box = await thumbs(page, 'y').boundingBox();
  if (!box) throw new Error('no box for the thumb');
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(5, y + 150, { steps: 5 });
  await expect(thumbs(page, 'y')).toBeVisible();
  await expect
    .poll(() =>
      scroll(viewport)
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(0);

  await page.mouse.up();
  await page.mouse.move(10, y + 160);
  await gridShows(page, 0);
}

/** A scroller inside a scroller, both overflowing. `outerOf` and `innerOf` are the element ids
 * their thumbs carry; `outerOnly` lies in the outer one and outside the inner one. */
export interface NestedScrollers {
  test: ScenarioTest;
  launch: NonNullable<Parameters<ScenarioFixtures['relaunch']>[0]> & { gitStream?: unknown };
  outerOf: string;
  innerOf: string;
  inner(page: UiPage): UiLocator;
  outerOnly(page: UiPage): UiLocator;
}

async function nestedShows(page: UiPage, nested: NestedScrollers): Promise<void> {
  const thumb = (of: string) => page.locator(`[data-testid="scroll-thumb-y"][data-of="${of}"]`);
  await nested.inner(page).hover();
  await expect(thumb(nested.innerOf)).toHaveCount(1);
  await expect(thumb(nested.outerOf)).toHaveCount(1);

  await nested.outerOnly(page).hover();
  await expect(thumb(nested.outerOf)).toHaveCount(1);
  await expect(thumb(nested.innerOf)).toHaveCount(0);
}

export function registerScrollbarScenarios(env: {
  test: ScenarioTest;
  /** Mocks `openGrid` needs, with the app's own stream mocks. */
  launch: NonNullable<Parameters<ScenarioFixtures['relaunch']>[0]> & { stream?: unknown };
  openGrid(page: UiPage): Promise<void>;
  nested: NestedScrollers;
}): void {
  const { test } = env;

  test('a scrollbar is hidden until the pointer is inside its scroller, and keeps its gutter', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch(env.launch);

    await env.openGrid(page);
    await gridKeepsItsGutter(page);
  });

  env.nested.test(
    'a nested scroller shows only while the pointer is inside it',
    async ({ relaunch }) => {
      const { window: page } = await relaunch(env.nested.launch);

      await nestedShows(page, env.nested);
    },
  );

  test('a dragged thumb stays shown after the pointer leaves the scroller', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch(env.launch);

    await env.openGrid(page);
    await gridKeepsADraggedThumb(page);
  });
}
