import { defaultLayout } from '@shared/domain/layout';
import { expect, scroll, style, test, type UiLocator, type UiPage } from './fixtures';
import { adeBoard, bandOfTask, adeCard as card, adeHead as head, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { keyGeometry } from './support/taskKey';
import { webStyle } from './support/twoDrivers';

// Task row: agent indicator leads, the read-only status cell follows. Backend half:
// adeflow TestTaskStepCell.

async function firstChildTestId(page: UiPage, selector: string): Promise<string | null> {
  return page
    .locator(selector)
    .first()
    .locator(':scope > :first-child')
    .getAttribute('data-testid');
}

test('the lead slot holds the agent indicator first and the task colour sits on the top edge', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  for (const id of ['T_bill', 'T_hooks']) {
    expect(await firstChildTestId(page, head(id))).toBe('ade-row-lead');
    await expect(
      page.locator(`${head(id)} ${t('ade-row-lead')} ${t('ade-card-sessions')}`),
    ).toHaveCount(1);
  }
  const box = await page.locator(`${head('T_bill')} ${t('ade-card-sessions')}`).boundingBox();
  expect(Math.round(box?.height ?? 0)).toBe(24);
  await expect(page.locator(t('ade-card-dot'))).toHaveCount(0);
  await expect(page.locator(`${t('ade-row-lead')} ${t('ade-task-line')}`)).toHaveCount(0);
  await page.locator(t('ade-load-all')).click();
  const none = page.locator(`${head('T_csv')} ${t('ade-row-lead')}`);
  await expect(none).toHaveCount(1);
  await expect(none.locator(t('ade-card-sessions'))).toHaveAttribute('data-sessions', 'none');
});

test('the status glyph is gone and the status cell leads the head', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(
    page.locator(`${t('ade-card-head')} ${t('ade-tag')}[data-kind="status"][data-color]`),
  ).toHaveCount(0);
  await expect(page.locator(head('T_cart')).locator(t('ade-status-cell'))).toHaveCount(1);
});

test('a Later shelf row leads with the slot and shows the status cell', async ({ relaunch }) => {
  const board = contract<{ tasks: { id: string; title: string }[] }>(
    'ade-shelf',
    'AdeTaskService.Board#shelves',
  );
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await page.locator(t('ade-tab-later')).click();
  await page.locator(t('ade-later')).waitFor();
  await expect(page.locator(t('ade-shelf-dot'))).toHaveCount(0);
  const row = page.locator(t('ade-shelf-row')).first();
  await expect(row).toHaveAttribute('data-hue', /.+/);
  await expect(row.locator(t('ade-task-line'))).toHaveCount(0);
  await expect(row.locator(t('ade-shelf-facts'))).toHaveCount(1);
  expect(await firstChildTestId(page, t('ade-shelf-row'))).toBe('ade-row-lead');
  await expect(row.locator(t('ade-status-cell'))).toHaveCount(1);
});

const heads = (page: UiPage) => page.locator(`${t('ade-card')} ${t('ade-card-head')}`);

const parkedDeps = () => [
  {
    channel: IPC.adeTaskBoard,
    response: adeBoard((b) => {
      const deps = b.tasks.find((x) => x.id === 'T_deps');
      if (deps) Object.assign(deps, { kind: 'parked' });
    }),
  },
];

test('a task card has a head band in its colour, branch rows stay on the plan ground', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, parkedDeps());
  await page.locator(t('ade-load-all')).click();
  const planBg = await style(page.locator(t('ade-plan')), 'background-color');
  const readCard = async (e: UiLocator) => {
    // A colour reads off what is painted, so the card is on screen first.
    await e.scrollIntoViewIfNeeded();
    const head = e.locator(t('ade-card-head'));
    const row = e.locator(t('ade-branch-row')).first();
    const hasHead = (await head.count()) > 0;
    return {
      id: await e.getAttribute('data-task-id'),
      bg: await style(e, 'background-color'),
      headBg: hasHead
        ? await head
            .first()
            .scrollIntoViewIfNeeded()
            .then(() => style(head.first(), 'background-color'))
        : '',
      rowBg: (await row.count()) > 0 ? await style(row, 'background-color') : planBg,
      marks: await head.locator(t('ade-task-line')).count(),
      swatches: await e.locator(t('ade-task-swatch')).count(),
    };
  };
  await page.mouse.move(2, 2);
  const cards: Awaited<ReturnType<typeof readCard>>[] = [];
  for (const e of await page.locator(t('ade-card')).all()) cards.push(await readCard(e));
  expect(cards.length).toBeGreaterThan(0);
  for (const c of cards) {
    expect(c.bg).toBe(planBg);
    expect(c.rowBg).toBe(planBg);
    expect(c.marks).toBe(0);
    expect(c.swatches).toBe(0);
    const band = bandOfTask(c.id as string);
    if (c.headBg) expect([band.rest, band.hover]).toContain(c.headBg);
  }
  await page.locator(head('T_bill')).scrollIntoViewIfNeeded();
  await expect(page.locator(head('T_bill'))).toHaveCSS(
    'background-color',
    bandOfTask('T_bill').rest,
  );
  await expect(
    page.locator(`${card('T_deps')} ${t('ade-tag')}[data-kind="noTracking"]`),
  ).toHaveCount(1);
  await page.locator(head('T_bill')).hover();
  await expect(page.locator(head('T_bill'))).toHaveCSS(
    'background-color',
    bandOfTask('T_bill').hover,
  );
  await page.locator(head('T_bill')).click();
  await expect(page.locator(card('T_bill'))).toHaveAttribute('aria-current', 'true');
});

test('a task card has a 1px edge in its colour (no left rail) and no outline', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, parkedDeps());
  await page.locator(t('ade-load-all')).click();
  const readCard = async (e: UiLocator) => ({
    // A card scrolled out of the list paints nothing to read on GPUI.
    seen: await e.scrollIntoViewIfNeeded(),
    id: await e.getAttribute('data-task-id'),
    current: (await e.getAttribute('aria-current')) === 'true',
    left: await style(e, 'border-left-width'),
    right: await style(e, 'border-right-width'),
    bottom: await style(e, 'border-bottom-width'),
    top: await style(e, 'border-top-width'),
    topStyle: await webStyle(e, 'border-top-style', 'solid'),
    topColor: await style(e, 'border-top-color'),
    // Neither a custom property nor an outline exists on GPUI.
    band: await webStyle(e, '--band', 'set'),
    outline: await webStyle(e, 'outline-style', 'none'),
    leftColor: await style(e, 'border-left-color'),
  });
  const read = async () => Promise.all((await page.locator(t('ade-card')).all()).map(readCard));
  await page.mouse.move(2, 2);
  const cards = await read();
  expect(cards.length).toBeGreaterThan(0);
  for (const c of cards) {
    expect([c.top, c.right, c.bottom, c.left]).toEqual(['1px', '1px', '1px', '1px']);
    expect(c.topColor).toBe(c.current ? 'rgb(212, 212, 216)' : bandOfTask(c.id as string).rest);
    expect(c.leftColor).toBe(c.topColor);
    expect(c.band).not.toBe('');
  }
  for (const c of cards) expect(c.topStyle).toBe('solid');
  const before = cards.find((c) => c.id === 'T_bill');
  await page.locator(head('T_bill')).click();
  await expect(page.locator(card('T_bill'))).toHaveAttribute('aria-current', 'true');
  const after = (await read()).find((c) => c.id === 'T_bill');
  expect(before?.topColor).toBe(bandOfTask('T_bill').rest);
  expect(after?.topColor).toBe('rgb(212, 212, 216)'); // --kira-fg
  expect(after?.leftColor).toBe(after?.topColor);
  expect([after?.top, after?.right, after?.bottom, after?.left]).toEqual([
    '1px',
    '1px',
    '1px',
    '1px',
  ]);
  expect(before?.outline).toBe('none');
  expect(after?.outline).toBe('none');
});

test('card head buttons stay inside the card with the panel open', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.locator(head('T_search')).click();
  await expect(page.locator(card('T_search'))).toHaveAttribute('aria-current', 'true');
  const overflow: (string | null)[] = [];
  for (const card of await page.locator(t('ade-card')).all()) {
    const add = card.locator(`${t('ade-card-head')} ${t('ade-card-add')}`).last();
    if ((await add.count()) === 0) continue;
    // The buttons show while the pointer is on the head.
    await card.locator(t('ade-card-head')).first().hover();
    const [outer, inner] = [await shownBox(card), await shownBox(add)];
    if (inner.x + inner.width > outer.x + outer.width + 0.5) {
      overflow.push(await card.getAttribute('data-task-id'));
    }
  }
  expect(overflow).toEqual([]);
  expect(await heads(page).count()).toBeGreaterThan(0);
});

test('card head fits at a narrow plan pane', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 960, height: 900 });
  await page.locator(head('T_search')).click();
  await expect(page.locator(card('T_search'))).toHaveAttribute('aria-current', 'true');
  const bad: unknown[] = [];
  for (const card of await page.locator(t('ade-card')).all()) {
    for (const head of await card.locator(t('ade-card-head')).all()) {
      const add = head.locator(t('ade-card-add')).last();
      // The buttons show while the pointer is on the head.
      await head.hover();
      const addBox = (await add.count()) > 0 ? await shownBox(add) : null;
      const headBox = await shownBox(head);
      const gap = addBox ? headBox.x + headBox.width - (addBox.x + addBox.width) : null;
      const { width: scrollWidth, clientWidth } = await scroll(head).read();
      const clipped = scrollWidth > clientWidth;
      const tight = gap !== null && gap < 8 - 1;
      if (clipped || tight) {
        bad.push({ id: await card.getAttribute('data-task-id'), scrollWidth, clientWidth, gap });
      }
    }
  }
  expect(bad).toEqual([]);
});

test('branch rows start with the depth indent, no lead cell', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(t('ade-branch-lead'))).toHaveCount(0);
  const row = page.locator(`${t('ade-branch-row')}[data-depth="0"]`).first();
  const body = row.locator(t('ade-branch-grid'));
  const rowBox = await row.boundingBox();
  const bodyBox = (await body.count()) > 0 ? await body.boundingBox() : null;
  const start = bodyBox && rowBox ? bodyBox.x - rowBox.x : -1;
  expect(start).toBeGreaterThanOrEqual(0);
  expect(start).toBeLessThan(16);
});

// Layout only. Line 2 of a branch row never clips: the label gives way, the chips keep their width.
for (const [name, width] of [
  ['the default 400px list', 1280],
  ['the 360px floor', 760],
] as const) {
  test(`branch row line 2 fits at ${name}`, async ({ relaunch }) => {
    const { window: page } = await openPlan(relaunch);
    await page.setViewportSize({ width, height: 900 });
    await page.locator(head('T_cart')).click();
    await expect(page.locator(card('T_cart'))).toHaveAttribute('aria-current', 'true');
    const plan = await page.locator(t('ade-plan')).boundingBox();
    expect(plan?.width ?? 0).toBeGreaterThanOrEqual(360);
    expect(plan?.width ?? 0).toBeLessThanOrEqual(400);
    let clipped = 0;
    for (const line of await page.locator(t('ade-branch-line2')).all()) {
      const { width: scrollWidth, clientWidth } = await scroll(line).read();
      if (scrollWidth > clientWidth) clipped++;
    }
    expect(clipped).toBe(0);
    const cart = page.locator(`${t('ade-branch-row')}[data-branch-id="b_cart"]`);
    await expect(cart.locator(t('ade-branch-merged'))).toHaveText(['dev ✓']);
    await expect(cart.locator(t('ade-branch-deployed'))).toHaveText(['▲staging ✓', '▲prod ✓']);
    await cart.locator(t('ade-branch-line2')).hover();
    await expect(page.locator(t('ade-branch-tip')).getByText('Deployed to').first()).toBeVisible();
  });
}

// The head's second line ends in the time cell.
const LINE2_LAST = ' > :nth-child(2) > :nth-child(2) > :last-child';

async function boxOf(loc: UiLocator) {
  return (await loc.count()) > 0 ? loc.first().boundingBox() : null;
}

/** A box to measure; a skipped element would pass the claim unseen. */
async function shownBox(loc: UiLocator) {
  const box = await boxOf(loc);
  if (!box) throw new Error('nothing to measure: no box');
  return box;
}

async function rightOf(loc: UiLocator): Promise<number | null> {
  const b = await boxOf(loc);
  return b ? b.x + b.width : null;
}

async function headGeometry(card: UiLocator, h: UiLocator) {
  const key = h.locator(t('ade-task-key'));
  const hasKey = (await key.count()) > 0;
  const k = await boxOf(key);
  const titleBox = await boxOf(h.locator(t('ade-card-title')));
  const statusBox = await boxOf(h.locator(t('ade-status-cell')));
  const timeBox = await boxOf(h.locator(`:scope${LINE2_LAST}`));
  let clipped = false;
  if (hasKey) {
    const { width, clientWidth } = await scroll(key.first()).read();
    clipped = width > clientWidth;
  }
  const rows = card.locator(t('ade-branch-row'));
  return {
    id: (await card.getAttribute('data-task-id')) ?? '',
    title: titleBox?.x,
    status: statusBox?.x,
    statusY:
      statusBox && titleBox
        ? statusBox.y + statusBox.height / 2 - (titleBox.y + titleBox.height / 2)
        : null,
    time: timeBox ? { x: timeBox.x, right: timeBox.x + timeBox.width, w: timeBox.width } : null,
    key: {
      text: hasKey ? await key.first().textContent() : null,
      x: k?.x ?? null,
      right: k ? k.x + k.width : null,
      titleRight: titleBox ? titleBox.x + titleBox.width : null,
      clipped,
    },
    meta: (await boxOf(h.locator(t('ade-card-meta'))))?.x,
    headH: (await boxOf(h))?.height,
    row: (await rows.count()) > 0 ? rows.first() : null,
  };
}

async function branchRowGeometry(row: UiLocator) {
  const cell = (i: number) => boxOf(row.locator(`:scope > :nth-child(2) > :nth-child(${i + 1})`));
  const tag = await cell(4);
  // A foreign branch leads with the owner pill, so its name sits right of the others.
  const foreign = (await row.locator(t('ade-owner-pill')).count()) > 0;
  return {
    pr: (await cell(3))?.x,
    tagRight: tag ? tag.x + tag.width : null,
    tag: tag ? tag.x + tag.width / 2 : null,
    name: foreign ? null : (await boxOf(row.locator(t('ade-branch-name'))))?.x,
    rowH: (await boxOf(row))?.height,
  };
}

async function rowGeometry(page: UiPage) {
  const heads: Awaited<ReturnType<typeof headGeometry>>[] = [];
  for (const card of await page.locator(t('ade-card')).all()) {
    for (const h of await card.locator(t('ade-card-head')).all()) {
      heads.push(await headGeometry(card, h));
    }
  }
  const rows = await Promise.all(heads.flatMap((h) => (h.row ? [branchRowGeometry(h.row)] : [])));
  const spanTitle: (number | undefined)[] = [];
  for (const span of await page.locator(t('ade-span-row')).all()) {
    spanTitle.push((await boxOf(span.locator(':scope > :nth-child(2)')))?.x);
  }
  return {
    title: heads.map((h) => h.title),
    spanTitle,
    status: heads.map((h) => h.status),
    statusY: heads.map((h) => h.statusY),
    time: heads.map((h) => h.time),
    pr: rows.map((r) => r.pr),
    tagRight: rows.map((r) => r.tagRight),
    keys: Object.fromEntries(heads.map((h) => [h.id, h.key])),
    meta: heads.map((h) => h.meta),
    headH: heads.map((h) => h.headH),
    name: rows.map((r) => r.name),
    tag: rows.map((r) => r.tag),
    rowH: rows.map((r) => r.rowH),
  };
}

/** Titles and branch names that are cut without an ellipsis. */
async function unmarkedCuts(page: UiPage): Promise<number> {
  let cuts = 0;
  const named = page.locator(`${t('ade-card-title')}, ${t('ade-branch-name')}`);
  for (const el of await named.all()) {
    const { width, clientWidth } = await scroll(el).read();
    if (width > clientWidth + 1 && (await style(el, 'text-overflow')) !== 'ellipsis') cuts++;
  }
  return cuts;
}

// Layout only. Heads and branch rows share fixed column tracks; hover never moves a box.
const LONG_TITLE =
  'Cart total test fails intermittently when the promo code and the gift card are applied in the same checkout session on Safari';
const gridBoard = adeBoard((b) => {
  Object.assign(b.tasks.find((x) => x.id === 'T_cart') ?? {}, { title: LONG_TITLE });
  Object.assign(b.tasks.find((x) => x.id === 'T_notif') ?? {}, { title: 'Fix' });
});

async function openColumns(
  relaunch: Parameters<typeof openPlan>[0],
  width: number,
  height: number,
  open: string,
): Promise<UiPage> {
  const widened = { ...defaultLayout, panel: { ...defaultLayout.panel, ade: { width: 340 } } };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: gridBoard },
    ...(open ? [] : [{ channel: IPC.layoutGetAll, response: widened }]),
  ]);
  await page.setViewportSize({ width, height });
  await page.locator(t('ade-load-all')).click();
  if (open) await page.locator(head(open)).click();
  return page;
}

for (const [name, width, height, open] of [
  ['the widened list', 1440, 1000, ''],
  ['the open-task list', 1280, 900, 'T_cart'],
] as const) {
  test(`plan rows keep fixed columns and hover never reflows (${name})`, async ({ relaunch }) => {
    const page = await openColumns(relaunch, width, height, open);

    const geo = await rowGeometry(page);
    const same = (xs: (number | null | undefined)[]) => {
      const v = xs.filter((x): x is number => typeof x === 'number');
      expect(v.length).toBeGreaterThan(3);
      expect(Math.max(...v) - Math.min(...v)).toBeLessThanOrEqual(1);
      return v[0];
    };
    expect(geo.spanTitle.length).toBeGreaterThan(0);
    expect(
      Math.max(...geo.spanTitle.map(Number)) - Math.min(...geo.spanTitle.map(Number)),
    ).toBeLessThanOrEqual(1);
    expect(Math.abs((geo.spanTitle[0] ?? 0) - (geo.title[0] ?? 0))).toBeLessThanOrEqual(1);
    const statusX = same(geo.status);
    expect(Math.abs((statusX ?? 0) - (geo.title[0] ?? 0))).toBeLessThanOrEqual(1);
    for (const dy of geo.statusY) expect(dy).toBeGreaterThan(8);
    const timed = geo.time.filter((x): x is { x: number; right: number; w: number } => x !== null);
    expect(timed.length).toBeGreaterThan(3);
    same(timed.map((x) => x.x));
    expect(Math.round(timed[0]?.w ?? 0)).toBe(50);
    expect(Math.abs((timed[0]?.x ?? 0) - (same(geo.pr) ?? 0))).toBeLessThanOrEqual(1);
    expect(Math.abs((timed[0]?.right ?? 0) - (same(geo.tagRight) ?? 0))).toBeLessThanOrEqual(1);
    expect(geo.keys.T_cart?.text).toBe('WEB-311');
    expect(geo.keys.T_search?.text).toBe('SRCH-41');
    expect(geo.keys.T_notif?.text).toBeNull();
    expect(geo.keys.T_bill?.text).toBeNull();
    for (const k of Object.values(geo.keys)) expect(k.clipped).toBe(false);
    same(geo.meta);
    same(geo.name);
    same(geo.tag);
    expect(new Set(geo.headH)).toEqual(new Set([44]));
    for (const h of geo.rowH) expect([28, 44]).toContain(Math.round(h ?? 0));

    const rounded = async (sel: string) => {
      const b = await boxOf(page.locator(sel));
      return b ? [b.x, b.width, b.height].map(Math.round) : null;
    };
    const boxes = () => {
      const c = '[data-testid="ade-card"][data-task-id="T_auth"]';
      const row = '[data-testid="ade-branch-row"][data-branch-id="b_auth"]';
      return Promise.all(
        [
          `${c} [data-testid="ade-card-title"]`,
          `${c} [data-testid="ade-status-cell"]`,
          `${c} [data-testid="ade-task-key"]`,
          `${row} [data-testid="ade-branch-name"]`,
        ].map(rounded),
      );
    };
    const before = await boxes();
    await page.locator(head('T_auth')).hover();
    expect(await boxes()).toEqual(before);
    await page.locator(head('T_search')).hover();
    const add = await page.locator(`${head('T_search')} ${t('ade-card-actions')}`).boundingBox();
    const searchKey = await page.locator(`${head('T_search')} ${t('ade-task-key')}`).boundingBox();
    expect(add).not.toBeNull();
    expect((add?.x ?? 0) + (add?.width ?? 0)).toBeLessThanOrEqual((searchKey?.x ?? 0) + 1);
    await page.locator(`${t('ade-branch-row')}[data-branch-id="b_auth"]`).hover();
    expect(await boxes()).toEqual(before);
  });

  test(`a plan head keeps its key whole beside the title (${name})`, { tag: '@web' }, async ({
    relaunch,
  }) => {
    const page = await openColumns(relaunch, width, height, open);
    const longGeo = await keyGeometry(
      page.locator(head('T_cart')),
      t('ade-card-title'),
      t('ade-task-key'),
    );
    const shortGeo = await keyGeometry(
      page.locator(head('T_search')),
      t('ade-card-title'),
      t('ade-task-key'),
    );
    for (const g of [longGeo, shortGeo]) {
      expect(g.key).not.toBeNull();
      expect(g.keyAfterTitle).toBe(true);
      expect(g.keyClipped).toBe(false);
    }
    // The key keeps its spot whatever the title length: same inset from the head's right edge.
    const inset = (g: typeof longGeo) => g.root.right - (g.key?.right ?? 0);
    expect(Math.abs(inset(longGeo) - inset(shortGeo))).toBeLessThanOrEqual(1);
    // The wide list has room for the whole title; the open-task list cuts it before the key.
    if (open) expect(longGeo.titleEllipsed).toBe(true);
    expect(longGeo.title.right).toBeLessThanOrEqual((longGeo.key?.x ?? 0) + 1);
    const timeRight = await rightOf(page.locator(`${head('T_search')}${LINE2_LAST}`));
    expect(Math.abs((shortGeo.key?.right ?? 0) - (timeRight ?? -99))).toBeLessThanOrEqual(1);
    expect(await unmarkedCuts(page)).toBe(0);
  });
}
