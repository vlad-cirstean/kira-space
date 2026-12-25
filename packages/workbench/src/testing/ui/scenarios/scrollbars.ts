import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { otherDriver, scroll, webPage } from '@workbench/testing/ui/driver/web';
import { webLocator } from '@workbench/testing/ui/webOnly';
import type { ScenarioFixtures, ScenarioTest } from './env';

// Scrollbar thumbs show only while the pointer is inside the scroller, no backend half. The browser
// probes injected scrollers under the bundled CSS (base.css); without a DOM the scrollers are the
// app's own: the data grid `openGrid` gets to, and the nested pair `nested` names.

const GUTTER = 12;

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

async function addProbe(page: UiPage, id: string, left: number, nested = false) {
  await webPage(page).evaluate(
    ({ id, left, nested }) => {
      const outer = document.createElement('div');
      outer.id = id;
      outer.style.cssText = `position:fixed;z-index:2147483647;top:80px;left:${left}px;width:200px;height:200px;overflow:auto;background:rgb(0, 0, 0)`;
      if (nested) {
        const inner = document.createElement('div');
        inner.id = `${id}-inner`;
        inner.style.cssText = 'width:150px;height:100px;overflow:auto;background:rgb(0, 0, 0)';
        const innerContent = document.createElement('div');
        innerContent.style.cssText = 'width:400px;height:800px';
        inner.append(innerContent);
        outer.append(inner);
      }
      const content = document.createElement('div');
      content.style.cssText = 'width:600px;height:1000px';
      outer.append(content);
      document.body.append(outer);
    },
    { id, left, nested },
  );
  return page.locator(`#${id}`);
}

async function boxOf(page: UiPage, selector: string): Promise<Box> {
  const box = await page.locator(selector).boundingBox();
  if (!box) throw new Error(`no box for ${selector}`);
  return box;
}

// Count strip pixels whose red channel differs from the black probe background.
async function thumbPixels(page: UiPage, box: Box, edge: 'right' | 'bottom'): Promise<number> {
  const clip =
    edge === 'right'
      ? { x: box.x + box.width - GUTTER, y: box.y, width: GUTTER, height: box.height - GUTTER }
      : { x: box.x, y: box.y + box.height - GUTTER, width: box.width - GUTTER, height: GUTTER };
  const png = (await webPage(page).screenshot({ clip })).toString('base64');
  return webPage(page).evaluate(async (data) => {
    const img = new Image();
    img.src = `data:image/png;base64,${data}`;
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = img.width;
    canvas.height = img.height;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('no 2d context');
    ctx.drawImage(img, 0, 0);
    const px = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let count = 0;
    for (let i = 0; i < px.length; i += 4) if (px[i] > 8) count++;
    return count;
  }, png);
}

// Without a browser a thumb is a mark that exists only while it is drawn.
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

  const shown = (page: UiPage, selector: string, edge: 'right' | 'bottom') =>
    expect
      .poll(async () => thumbPixels(page, await boxOf(page, selector), edge))
      .toBeGreaterThan(0);
  const hidden = (page: UiPage, selector: string, edge: 'right' | 'bottom') =>
    expect.poll(async () => thumbPixels(page, await boxOf(page, selector), edge)).toBe(0);

  async function centre(page: UiPage, selector: string) {
    const b = await boxOf(page, selector);
    await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  }

  test('a scrollbar is hidden until the pointer is inside its scroller, and keeps its gutter', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch(env.launch);
    if (otherDriver(page)) {
      await env.openGrid(page);
      await gridKeepsItsGutter(page);
      return;
    }
    const a = await addProbe(page, 'sb-a', 40);
    await addProbe(page, 'sb-b', 300);
    await page.mouse.move(5, 5);
    await hidden(page, '#sb-a', 'right');
    await hidden(page, '#sb-a', 'bottom');
    const size = () => webLocator(a).evaluate((el) => [el.clientWidth, el.clientHeight]);
    const idle = await size();

    await centre(page, '#sb-a');
    await shown(page, '#sb-a', 'right');
    await shown(page, '#sb-a', 'bottom');
    await hidden(page, '#sb-b', 'right');
    expect(await size()).toEqual(idle);

    await page.mouse.move(5, 5);
    await hidden(page, '#sb-a', 'right');
  });

  env.nested.test(
    'a nested scroller shows only while the pointer is inside it',
    async ({ relaunch }) => {
      const { window: page } = await relaunch(env.nested.launch);
      if (otherDriver(page)) {
        await nestedShows(page, env.nested);
        return;
      }
      await addProbe(page, 'sb-n', 300, true);
      await page.mouse.move(5, 5);

      await centre(page, '#sb-n-inner');
      await shown(page, '#sb-n-inner', 'right');
      await shown(page, '#sb-n', 'right');

      const outer = await boxOf(page, '#sb-n');
      await page.mouse.move(outer.x + 60, outer.y + outer.height - 40);
      await shown(page, '#sb-n', 'right');
      await hidden(page, '#sb-n-inner', 'right');
    },
  );

  test('a dragged thumb stays shown after the pointer leaves the scroller', async ({
    relaunch,
  }) => {
    const { window: page } = await relaunch(env.launch);
    if (otherDriver(page)) {
      await env.openGrid(page);
      await gridKeepsADraggedThumb(page);
      return;
    }
    const a = await addProbe(page, 'sb-a', 40);
    await centre(page, '#sb-a');
    await shown(page, '#sb-a', 'right');

    const box = await boxOf(page, '#sb-a');
    const x = box.x + box.width - GUTTER / 2;
    const y = box.y + 10;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 50, y + 150, { steps: 5 });
    await shown(page, '#sb-a', 'right');
    await expect
      .poll(() =>
        scroll(a)
          .read()
          .then((s) => s.top),
      )
      .toBeGreaterThan(0);

    await page.mouse.up();
    await page.mouse.move(x + 60, y + 160);
    await hidden(page, '#sb-a', 'right');
  });
}
