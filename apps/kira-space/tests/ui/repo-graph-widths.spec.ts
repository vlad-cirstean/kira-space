import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import {
  chunkedRows,
  manyRowShas,
  persistedViewState,
  realisticRows,
  refsAtTip,
  restorePortGraph,
} from './support/gitUiPortFixtures';

// Column widths: a persisted layout is restored as saved, every drag handle sits on its cell
// boundary, and the grid never scrolls horizontally.

const grid = '[data-testid="commit-grid"]';
const SAVED = { author: 180, date: 130, graph: 110 };

async function boot(relaunch: Parameters<typeof restorePortGraph>[0]): Promise<UiPage> {
  const page = await restorePortGraph(
    relaunch,
    { ...persistedViewState(0), columnWidths: SAVED },
    chunkedRows(realisticRows(80), 80),
    { 'refs.list': refsAtTip(manyRowShas(0)) },
  );
  await page.setViewportSize({ width: 1280, height: 760 });
  await expect(page.locator(`${grid} ${part('grid-row')}[data-row="12"]`)).toBeVisible();
  return page;
}

/** Left edges and widths of the four cells of row 0, in column order. */
const cells = (page: UiPage) =>
  page.evaluate(() =>
    Array.from(
      document.querySelectorAll(`[data-testid="commit-grid"] .slick-row[data-row="0"] .slick-cell`),
    ).map((el) => {
      const box = el.getBoundingClientRect();
      return { left: box.left, width: box.width };
    }),
  );

const handleCenter = async (page: UiPage, name: string): Promise<number> => {
  const box = await page.getByRole('separator', { name }).boundingBox();
  if (!box) throw new Error(`${name}: no handle box`);
  return box.x + box.width / 2;
};

// The grid re-lays out on an rAF, then handles follow in a Vue flush; poll until that settles.
async function expectLayoutConsistent(page: UiPage): Promise<void> {
  await expect(async () => {
    await assertLayoutConsistent(page);
  }).toPass();
}

async function assertLayoutConsistent(page: UiPage): Promise<void> {
  const [graph, message, author, date] = await cells(page);
  expect(graph.left + graph.width).toBeCloseTo(message.left, 0);
  expect(message.left + message.width).toBeCloseTo(author.left, 0);
  expect(author.left + author.width).toBeCloseTo(date.left, 0);
  expect(Math.abs((await handleCenter(page, 'Resize graph column')) - message.left)).toBeLessThan(
    3,
  );
  expect(Math.abs((await handleCenter(page, 'Resize author column')) - author.left)).toBeLessThan(
    3,
  );
  expect(Math.abs((await handleCenter(page, 'Resize date column')) - date.left)).toBeLessThan(3);
  const overflow = await page
    .locator(`${grid} ${part('grid-viewport-top')}.slick-viewport-left`)
    .evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
}

async function drag(page: UiPage, name: string, dx: number): Promise<void> {
  const box = await page.getByRole('separator', { name }).boundingBox();
  if (!box) throw new Error(`${name}: no handle box`);
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y, { steps: 6 });
  await page.mouse.up();
  await expect
    .poll(async () => Math.abs((await handleCenter(page, name)) - (x + dx)))
    .toBeLessThan(3);
}

test('saved column widths are restored and every handle sits on its cell boundary', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  await expect
    .poll(async () => {
      const [, , author, date] = await cells(page);
      return [Math.round(author.width), Math.round(date.width)];
    })
    .toEqual([SAVED.author, SAVED.date]);
  await expectLayoutConsistent(page);
});

test('dragging the author, date and graph handles moves that boundary with the pointer', async ({
  relaunch,
}) => {
  const page = await boot(relaunch);
  await expectLayoutConsistent(page);

  const before = await cells(page);
  await drag(page, 'Resize author column', -40);
  await expectLayoutConsistent(page);
  const afterAuthor = await cells(page);
  expect(Math.round(afterAuthor[2].width - before[2].width)).toBe(40);
  expect(Math.round(afterAuthor[3].width)).toBe(Math.round(before[3].width));

  await drag(page, 'Resize date column', -30);
  await expectLayoutConsistent(page);
  const afterDate = await cells(page);
  expect(Math.round(afterDate[3].width - afterAuthor[3].width)).toBe(30);

  await drag(page, 'Resize graph column', 25);
  await expectLayoutConsistent(page);
  const afterGraph = await cells(page);
  expect(Math.round(afterGraph[0].width - afterDate[0].width)).toBe(25);
});
