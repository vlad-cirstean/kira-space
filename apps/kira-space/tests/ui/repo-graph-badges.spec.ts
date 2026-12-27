import { expect, part, test, type UiLocator, type UiPage } from './fixtures';
import {
  chunkedRows,
  manyRowShas,
  openPortGraph,
  PORT_CONTROL,
  type Relaunch,
  realisticRows,
  refsAtTip,
} from './support/gitUiPortFixtures';

// Badge-line geometry on a realistic history: the strip must not clip mid-badge or hide the +N
// chip.

const grid = '[data-testid="commit-grid"]';
const row = (p: UiPage, n: number) => p.locator(`${grid} ${part('grid-row')}[data-row="${n}"]`);
const message = (p: UiPage, n: number) => row(p, n).locator(part('grid-cell-message'));
const detail = (p: UiPage) => p.locator('[data-testid="detail-region"]');

const SIX_REF_ROW = 0;
const TWO_REF_ROW = 12;
const PLAIN_ROW = 1;

async function bootRealistic(relaunch: Relaunch): Promise<UiPage> {
  const page = await openPortGraph(relaunch, {
    control: PORT_CONTROL,
    chunks: chunkedRows(realisticRows(60), 60),
    results: { 'refs.list': refsAtTip(manyRowShas(0)) },
  });
  await page.setViewportSize({ width: 1280, height: 760 });
  await expect(row(page, TWO_REF_ROW)).toBeVisible();
  return page;
}

async function setDetailOpen(page: UiPage, open: boolean): Promise<void> {
  const isOpen = (await detail(page).count()) > 0;
  if (isOpen === open) return;
  if (open) await row(page, PLAIN_ROW).click();
  else await page.keyboard.press('Escape');
  await expect(detail(page)).toHaveCount(open ? 1 : 0);
  await expect(row(page, TWO_REF_ROW)).toBeVisible();
}

async function rect(l: UiLocator) {
  const box = await l.boundingBox();
  if (!box) throw new Error('element has no box');
  const { x, y, width, height } = box;
  return { left: x, right: x + width, top: y, bottom: y + height, width, height };
}

async function expectBadgeLineGeometry(page: UiPage): Promise<void> {
  const plain = await rect(row(page, PLAIN_ROW));
  for (const n of [SIX_REF_ROW, TWO_REF_ROW]) {
    const decorated = await rect(row(page, n));
    const strip = await rect(message(page, n).locator('> *').first());
    const subject = await rect(message(page, n).locator('[data-testid="message-subject"]'));
    const badge = await rect(message(page, n).locator('[data-kira-tip]').first());
    expect(strip.bottom).toBeLessThanOrEqual(subject.top + 0.5);
    expect(Math.abs(decorated.height - (plain.height + badge.height))).toBeLessThanOrEqual(1);

    const node = await rect(
      row(page, n)
        .locator(`[data-testid="graph-svg"] ${part('graph-node')}`)
        .first(),
    );
    expect(
      Math.abs(node.top + node.height / 2 - (subject.top + subject.height / 2)),
    ).toBeLessThanOrEqual(2);
  }

  const rows = await Promise.all(
    (await page.locator(`${grid} ${part('grid-row')}`).all()).map(async (el) => ({
      row: Number(await el.getAttribute('data-row')),
      ...(await rect(el)),
    })),
  );
  rows.sort((a, b) => a.row - b.row);
  for (let i = 1; i < rows.length; i++) {
    expect(Math.abs(rows[i].top - rows[i - 1].bottom)).toBeLessThanOrEqual(1);
  }
}

async function expectBadgesWhole(page: UiPage): Promise<void> {
  for (const n of [SIX_REF_ROW, TWO_REF_ROW]) {
    const cell = await rect(message(page, n));
    const badges = message(page, n).locator('[data-kira-tip]');
    const count = await badges.count();
    expect(count).toBeGreaterThan(0);
    for (let i = 0; i < count; i++) {
      const badge = badges.nth(i);
      const box = await rect(badge);
      // Content that overflows the badge ends right of its box.
      const parts = await badge.locator('> *').all();
      const widest = Math.max(
        box.right,
        ...(await Promise.all(parts.map(rect))).map((r) => r.right),
      );
      // The label follows the icon; the overflow chip has neither and is its own label.
      const label = badge.locator('> :not([data-testid="badge-icon"])');
      const info = {
        left: box.left,
        right: box.right,
        boxClipped: widest > box.right + 1,
        labelWidth: (await label.count()) > 0 ? (await rect(label.first())).width : box.width,
        tip: (await badge.getAttribute('data-kira-tip')) ?? '',
      };
      expect(info.left).toBeGreaterThanOrEqual(cell.left - 0.5);
      expect(info.right).toBeLessThanOrEqual(cell.right + 0.5);
      expect(info.boxClipped, info.tip).toBe(false);
      expect(info.labelWidth, info.tip).toBeGreaterThan(8);
    }
  }
}

async function expectPlusChip(page: UiPage): Promise<void> {
  const badges = message(page, SIX_REF_ROW).locator('[data-kira-tip]');
  await expect(badges).toHaveCount(4);
  const chip = badges.last();
  await expect(chip).toHaveText('+3');
  await expect(chip).toBeVisible();
  const tip = (await chip.getAttribute('data-kira-tip')) ?? '';
  for (const name of [
    'main',
    'origin/main',
    'feature/graph-badge-clipping-regression-investigation',
    'origin/feature/graph-badge-clipping-regression-investigation',
    'v2.0.0-rc.1',
    'feature/very-long-branch-name-for-the-second-lane',
  ]) {
    expect(tip).toContain(name);
  }
}

for (const detailOpen of [true, false]) {
  test(`badge line, whole badges and +N chip hold with the detail pane ${detailOpen ? 'open' : 'closed'}`, async ({
    relaunch,
  }) => {
    const page = await bootRealistic(relaunch);
    await setDetailOpen(page, detailOpen);
    await expectBadgeLineGeometry(page);
    await expectBadgesWhole(page);
    await expectPlusChip(page);
  });
}

test('dragging the author column wide leaves the badges whole and the +N chip visible', async ({
  relaunch,
}) => {
  const page = await bootRealistic(relaunch);
  await setDetailOpen(page, false);

  const handle = page.getByRole('separator', { name: 'Resize author column' });
  const box = await handle.boundingBox();
  if (!box) throw new Error('author resize handle has no box');
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(box.x - 200, y, { steps: 8 });
  await page.mouse.up();

  const narrow = await rect(message(page, SIX_REF_ROW));
  expect(narrow.width).toBeLessThan(500);
  await expectBadgeLineGeometry(page);
  await expectBadgesWhole(page);
  await expectPlusChip(page);
});
