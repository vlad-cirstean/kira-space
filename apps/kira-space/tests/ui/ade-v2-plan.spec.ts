import type { Page } from '@playwright/test';
import { defaultLayout } from '@shared/domain/layout';
import { expect, test } from './fixtures';
import {
  adeBoard,
  adeFixture,
  adeHistory,
  BAND_RGB,
  bandOf,
  bandOfTask,
  FIXED_NOW,
  openPlan,
} from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

interface BoardFx {
  plan: {
    orderRev: string;
    order: string[];
    day: Record<string, string>;
    unpushed: Record<string, boolean>;
  };
  branches: { id: string; conflictCheck: string; conflictCheckReason: string }[];
  repos: { codeRepoId: string }[];
}

const card = (page: Page, taskId: string) =>
  page.locator(`[data-testid="ade-card"][data-task-id="${taskId}"]`);

test('shows the first 10 items, loads all and collapses back', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const tasks = page.locator('[data-testid="ade-task"]');
  await expect(tasks).toHaveCount(10);
  await page.locator('[data-testid="ade-load-all"]').click();
  await expect(tasks).toHaveCount(12);
  await expect(page.locator('[data-testid="ade-load-all"]')).toHaveCount(0);
  await page.locator('[data-testid="ade-collapse"]').click();
  await expect(tasks).toHaveCount(10);
  await expect(page.locator('[data-testid="ade-load-all"]')).toContainText(
    'Load all items · 2 more',
  );
});

test('loads the archived history into the day bands', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const load = page.locator('[data-testid="ade-load-history"]');
  await expect(load).toContainText('History');
  await load.hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
    '5 archived tasks in the last 2 weeks',
  );
  await load.click();
  await expect(page.locator('[data-testid="ade-history-row"]')).toHaveCount(5);
  await expect(load).toContainText('Hide history');
  await load.click();
  await expect(page.locator('[data-testid="ade-history-row"]')).toHaveCount(0);
});

test('a task archived today stays hidden until History opens, name first', async ({ relaunch }) => {
  const history = adeHistory((h) => {
    const entry = h.history.find((e) => e.taskId === 'H_1');
    if (entry) entry.archivedAt = FIXED_NOW - 36e5;
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskHistory, response: history },
  ]);
  const rows = page.locator('[data-testid="ade-history-row"]');
  const load = page.locator('[data-testid="ade-load-history"]');
  await expect(rows).toHaveCount(0);
  await expect(bandOf(page, 0).locator('[data-testid="ade-history-row"]')).toHaveCount(0);
  await expect(load).toContainText('5');
  await load.click();
  const row = bandOf(page, 0).locator('[data-testid="ade-history-row"][data-task-id="H_1"]');
  await expect(row).toBeVisible();
  await expect(row).toContainText('Audit log for admin actions');
  const box = await row.locator('span.font-medium').boundingBox();
  expect(box?.width ?? 0).toBeGreaterThan(80);
  await load.click();
  await expect(rows).toHaveCount(0);
});

test('weekend bands carry the hatched pattern; workdays do not', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const weekend = page.locator('[data-testid="ade-day-band"][data-weekend]');
  expect(await weekend.count()).toBeGreaterThan(0);
  const image = (band: ReturnType<Page['locator']>) =>
    band
      .locator('[data-testid="ade-band-drop"]')
      .evaluate((el) => getComputedStyle(el).backgroundImage);
  expect(await image(weekend.first())).toContain('repeating-linear-gradient');
  expect(await image(weekend.first())).toContain('rgb(50, 50, 55)');
  expect(await image(bandOf(page, 0))).toBe('none');
  const rowHeight = await page.evaluate(() =>
    Number.parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--kira-row-height'),
    ),
  );
  const emptyDrop = weekend
    .filter({ hasNot: page.locator('[data-task-id]') })
    .first()
    .locator('[data-testid="ade-band-drop"]');
  const drop = await emptyDrop.boundingBox();
  expect(drop?.height ?? 0).toBeGreaterThanOrEqual(rowHeight);
});

test('branch status tags keep their tones', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskChangeRequests,
      response: { ...adeFixture<object>('change-requests'), branches: {} },
    },
  ]);
  await page.locator('[data-testid="ade-load-all"]').click();
  const tags = await page
    .locator('[data-testid="ade-branch-row"] [data-testid="ade-tag"]')
    .evaluateAll((els) =>
      els.map((el) => ({
        text: (el.getAttribute('aria-label') ?? '').trim(),
        tone: el.getAttribute('data-tone'),
      })),
    );
  const toneOf = (text: string) => tags.filter((x) => x.text === text).map((x) => x.tone);
  expect(toneOf('Merged').length).toBeGreaterThan(0);
  expect(new Set(toneOf('Merged'))).toEqual(new Set(['purple']));
  expect(toneOf('Clean').length).toBeGreaterThan(0);
  expect(new Set(toneOf('Clean'))).toEqual(new Set(['green']));
  expect(tags.some((x) => x.tone === 'blue')).toBe(true);
});

test('a draft row says no branch once', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator('[data-testid="ade-load-all"]').click();
  const row = page.locator('[data-testid="ade-branch-row"][data-branch-id="d_csv_api"]');
  await expect(row.locator('[data-testid="ade-branch-name"]')).toHaveText('New branch');
  await expect(row.locator('[data-testid="ade-branch-context"]')).toHaveText('Forks from main');
  await expect(row).not.toContainText(/no branch/i);
});

test('a card shows its agent sessions as one state; click opens the Sessions tab', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const state = (id: string) => card(page, id).locator('[data-testid="ade-card-sessions"]');
  await expect(state('T_bill')).toHaveAttribute('data-state', 'input');
  await expect(
    card(page, 'T_bill').locator('[data-testid="ade-row-lead"] [data-testid="ade-card-sessions"]'),
  ).toHaveCount(1);
  await expect(state('T_hooks')).toHaveAttribute('data-state', 'running');
  await expect(state('T_hooks')).toContainText('2');
  await expect(state('T_notif')).toHaveAttribute('data-state', 'running');
  await expect(state('T_notif')).not.toContainText('1');
  await expect(state('T_cart')).toHaveAttribute('data-state', 'finished');
  await state('T_hooks').click();
  await expect(page.locator('[data-testid="ade-sessions-tab"]')).toBeVisible();
});

test('a card shows its step, progress, span and a one-line title with the full text in its tooltip', async ({
  relaunch,
}) => {
  const longTitle =
    'Push notification settings with quiet hours, per-channel digests and a very long title';
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskBoard,
      response: adeBoard((b) => {
        const t = b.tasks.find((x) => x.id === 'T_push') as { title: string } | undefined;
        if (t) t.title = longTitle;
      }),
    },
    {
      channel: IPC.layoutGetAll,
      response: { ...defaultLayout, panel: { ...defaultLayout.panel, ade: { width: 340 } } },
    },
  ]);
  await page.setViewportSize({ width: 900, height: 900 });
  const search = card(page, 'T_search');
  await expect(search.locator('[data-testid="ade-step-label"]')).toHaveText('Make CI green 3/6');
  await expect(search).toContainText('50.0%');
  const meta = search.locator('[data-testid="ade-card-meta"]');
  await expect(meta).toHaveText('3d → Mon 28');
  await expect(meta).not.toContainText('web-app');
  await expect(search.locator('[data-testid="ade-task-key"]')).toHaveText('SRCH-41');
  await expect(search.locator('[data-testid="ade-card-title"]')).toHaveText('Search v2');
  const title = card(page, 'T_push').locator('[data-testid="ade-card-title"]');
  await expect(title).toHaveText(longTitle);
  const line = await title
    .locator('span')
    .first()
    .evaluate((el) => {
      const s = getComputedStyle(el);
      return {
        textOverflow: s.textOverflow,
        whiteSpace: s.whiteSpace,
        cut: el.scrollWidth > el.clientWidth,
      };
    });
  expect(line).toEqual({ textOverflow: 'ellipsis', whiteSpace: 'nowrap', cut: true });
  await title.hover();
  await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(longTitle);
});

test('the Plan shows 7 days; later work sits in Later with its date; no date control', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await page.locator('[data-testid="ade-load-all"]').click();
  for (let k = 0; k <= 6; k++) await expect(bandOf(page, k)).toBeVisible();
  await expect(bandOf(page, 7)).toHaveCount(0);
  await expect(bandOf(page, 8)).toHaveCount(0);
  const later = bandOf(page, 9999);
  const ids = await later
    .locator('[data-testid="ade-card"]')
    .evaluateAll((els) => els.map((el) => el.getAttribute('data-task-id')));
  expect(ids.indexOf('T_alerts')).toBeGreaterThanOrEqual(0);
  expect(ids.indexOf('T_alerts')).toBeLessThan(ids.indexOf('T_csv'));
  await expect(card(page, 'T_alerts').locator('[data-testid="ade-card-meta"]')).toHaveText(
    'Tue 29 Sep',
  );
  await expect(card(page, 'T_csv').locator('[data-testid="ade-card-meta"]')).toHaveText(
    'Wed 30 Sep',
  );
  await expect(page.locator('[data-testid="ade-more-week"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-add-day"]')).toHaveCount(0);
});

test('branch rows show base markers and the derived branch tags', async ({ relaunch }) => {
  const board = adeFixture<BoardFx>('board');
  const deps = board.branches.find((b) => b.id === 'b_deps');
  if (!deps) throw new Error('fixture lost b_deps');
  deps.conflictCheck = 'failed';
  deps.conflictCheckReason = 'merge-tree exited 128';
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);

  const markers = await page.locator('[data-testid="ade-base-marker"]').allInnerTexts();
  expect(markers.map((m) => m.replace(/\s+/g, ''))).toContain('search-schema');
  const tags = await page
    .locator('[data-testid="ade-tag"]')
    .evaluateAll((els) => els.map((el) => el.getAttribute('aria-label') ?? ''));
  expect(tags).toContain('3 behind main');
  expect(tags).toContain('Checking…');
  expect(tags).toContain('Conflict check failed');
  expect(tags).toContain('Setup failed');
});

test('Refresh all sends every repo the plan shows', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskRefresh, response: adeFixture('refresh') },
  ]);
  const calls = () => control.log().filter((e) => e.channel === IPC.adeTaskRefresh);
  await page.locator('[data-testid="ade-refresh-all"]').click();
  await expect.poll(() => calls().length).toBe(1);
  expect(calls()[0]?.args).toEqual({
    codeRepoIds: adeFixture<BoardFx>('board').repos.map((r) => r.codeRepoId),
  });
});

/** Waits for the drag to begin: the layout shifts then, so target boxes read earlier are stale. */
async function dragBegun(page: Page): Promise<void> {
  await expect(page.locator('[data-testid="ade-plan"]')).toHaveAttribute('data-dragging', 'true');
  await page.evaluate(
    () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
  );
}

/** Presses a card and moves far enough to start the drag. */
async function pickUp(page: Page, from: { x: number; y: number; height: number }): Promise<void> {
  const grabY = from.y + Math.min(16, from.height / 2);
  await page.mouse.move(from.x + 120, grabY);
  await page.mouse.down();
  await page.mouse.move(from.x + 60, grabY + 20, { steps: 4 });
  await dragBegun(page);
}

/** Moves the held pointer to `spot()`, waits for the layout to stop moving, then aims again. A band
 * the pointer crosses opens its slot and pushes the bands below it down, so the spot read before
 * the move is stale after it. */
async function aimAt(page: Page, spot: () => Promise<{ x: number; y: number }>): Promise<void> {
  const first = await spot();
  await page.mouse.move(first.x, first.y, { steps: 12 });
  let last = '';
  await expect
    .poll(async () => {
      const now = JSON.stringify(await spot());
      const same = now === last;
      last = now;
      return same;
    })
    .toBe(true);
  const at = await spot();
  await page.mouse.move(at.x, at.y, { steps: 4 });
}

/** Drags a card onto a day band, waiting for layout to settle first. */
async function dragCardToBand(
  page: Page,
  taskId: string,
  day: number,
  target: 'ade-band-drop' | 'ade-band-head' = 'ade-band-drop',
): Promise<void> {
  const drop = bandOf(page, day).locator(`[data-testid="${target}"]`);
  await card(page, taskId).scrollIntoViewIfNeeded();
  const geometry = async () =>
    JSON.stringify([await card(page, taskId).boundingBox(), await drop.boundingBox()]);
  let last = '';
  await expect
    .poll(async () => {
      const now = await geometry();
      const settled = now === last;
      last = now;
      return settled;
    })
    .toBe(true);
  const [from, to] = JSON.parse(last) as [DOMRect | null, DOMRect | null];
  if (!from || !to) throw new Error('drag geometry missing');
  await pickUp(page, from);
  // Below the band's last card means "append"; the top padding means "before the first card".
  const slot = bandOf(page, day).locator('[data-testid="ade-drop-slot"]');
  await aimAt(page, async () => {
    const rect = await drop.boundingBox();
    if (!rect) throw new Error('drop target missing');
    return {
      x: rect.x + 4,
      y: target === 'ade-band-head' ? rect.y + rect.height / 2 : rect.y + rect.height - 2,
    };
  });
  await expect(slot).toBeVisible();
  await page.mouse.up();
}

test('dragging a card to another day writes the plan once, with no dialog', async ({
  relaunch,
}) => {
  const board = adeFixture<BoardFx>('board');
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 2400 });
  await dragCardToBand(page, 'T_deps', 6);

  const calls = () => control.log().filter((e) => e.channel === IPC.adeTaskSetPlan);
  await expect.poll(() => calls().length).toBe(1);
  expect(calls()[0]?.args).toEqual({
    orderRev: board.plan.orderRev,
    order: [...board.plan.order.filter((id) => id !== 'T_deps'), 'T_deps'],
    days: { T_deps: '2026-09-28' },
  });
  await expect(page.locator('[data-testid="ade-confirm-dialog"]')).toHaveCount(0);
});

// Backend half: adeflow SetPlan scenarios. Dragging between two cards shows the snap slot and
// writes the order.
test('dragging between two cards shows the slot between them and writes the order', async ({
  relaunch,
}) => {
  const board = adeFixture<BoardFx>('board');
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 2400 });
  const ids = await bandOf(page, 3)
    .locator('[data-testid="ade-card"]')
    .evaluateAll((els) => els.map((el) => el.getAttribute('data-task-id') ?? ''));
  expect(ids.length).toBeGreaterThanOrEqual(2);
  const [upper, lower] = ids as [string, string];
  const dragged = await bandOf(page, 1)
    .locator('[data-testid="ade-card"]')
    .first()
    .getAttribute('data-task-id');
  if (!dragged) throw new Error('no card to drag');
  await card(page, dragged).scrollIntoViewIfNeeded();
  const from = await card(page, dragged).boundingBox();
  if (!from) throw new Error('drag source missing');
  await pickUp(page, from);
  const slot = bandOf(page, 3).locator('[data-testid="ade-drop-slot"]');
  // The slot opens in each band the pointer crosses: aim at the gap above the lower card.
  await aimAt(page, async () => {
    const rect = await card(page, lower).boundingBox();
    if (!rect) throw new Error('lower card missing');
    return { x: rect.x + 40, y: rect.y - 8 };
  });
  await expect(slot).toBeVisible();
  const [above, gap, below] = await Promise.all([
    card(page, upper).boundingBox(),
    slot.boundingBox(),
    card(page, lower).boundingBox(),
  ]);
  expect((gap?.y ?? 0) + (gap?.height ?? 0)).toBeLessThanOrEqual(below?.y ?? 0);
  expect(gap?.y ?? 0).toBeGreaterThanOrEqual((above?.y ?? 0) + (above?.height ?? 0));
  await page.mouse.up();

  const calls = () => control.log().filter((e) => e.channel === IPC.adeTaskSetPlan);
  await expect.poll(() => calls().length).toBe(1);
  const order = board.plan.order.filter((id) => id !== dragged);
  order.splice(order.indexOf(lower), 0, dragged);
  expect(calls()[0]?.args).toMatchObject({ orderRev: board.plan.orderRev, order });
});

test('dragging a review card to another day pins it', async ({ relaunch }) => {
  const board = adeFixture<BoardFx>('board');
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 3200 });
  await page.locator('[data-testid="ade-load-all"]').click();
  await dragCardToBand(page, 'R_sara', 6);

  const calls = () => control.log().filter((e) => e.channel === IPC.adeTaskSetPlan);
  await expect.poll(() => calls().length).toBe(1);
  expect(calls()[0]?.args).toEqual({
    orderRev: board.plan.orderRev,
    order: [...board.plan.order.filter((id) => id !== 'R_sara'), 'R_sara'],
    days: { R_sara: '2026-09-28' },
  });
});

test('a review with a plan day sits on that day', async ({ relaunch }) => {
  const board = adeFixture<BoardFx>('board');
  board.plan.day.R_sara = '2026-09-28';
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await page.locator('[data-testid="ade-load-all"]').click();
  await expect(
    bandOf(page, 6).locator('[data-testid="ade-card"][data-task-id="R_sara"]'),
  ).toBeVisible();
});

test('the day-off confirm says what moves, offers Cancel and Escape leaves the plan alone', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 2400 });
  await bandOf(page, 0).locator('[data-testid="ade-band-label"]').click({ button: 'right' });
  await page.locator('[data-testid="menu-item-ade-day-toggle"]').click();
  const dialog = page.locator('[data-testid="ade-confirm-dialog"]');
  await expect(dialog).toContainText('Move tasks?');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  await expect(dialog.locator('[data-testid="ade-confirm-yes"]')).toHaveText('Move');
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  expect(control.log().filter((e) => e.channel === IPC.adeTaskSetPlan)).toHaveLength(0);
});

test('a card is a 6px rounded box with a 1px edge in its task colour on the plan ground, 8px from its same-day neighbour', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const box = card(page, 'T_search');
  const style = await box.evaluate((el) => {
    const s = getComputedStyle(el);
    return {
      radius: s.borderTopLeftRadius,
      top: s.borderTopWidth,
      left: s.borderLeftWidth,
      topColor: s.borderTopColor,
      leftColor: s.borderLeftColor,
      rightColor: s.borderRightColor,
      bottomColor: s.borderBottomColor,
      right: s.borderRightWidth,
      bottom: s.borderBottomWidth,
      bg: s.backgroundColor,
    };
  });
  expect({
    radius: style.radius,
    top: style.top,
    left: style.left,
    right: style.right,
    bottom: style.bottom,
  }).toEqual({ radius: '6px', top: '1px', left: '1px', right: '1px', bottom: '1px' });
  expect([style.rightColor, style.bottomColor]).toEqual([style.topColor, style.topColor]);
  expect(style.topColor).toBe(style.leftColor);
  expect(style.topColor).toBe(bandOfTask('T_search').rest);
  const [chrome, plan] = await Promise.all([
    page.evaluate(() => {
      const span = document.createElement('span');
      span.style.color = 'var(--kira-bg-chrome)';
      document.body.appendChild(span);
      const color = getComputedStyle(span).color;
      span.remove();
      return color;
    }),
    page.locator('[data-testid="ade-plan"]').evaluate((el) => getComputedStyle(el).backgroundColor),
  ]);
  expect(plan).toBe(chrome);
  expect(style.bg).toBe(plan);
  const head = await box.locator('[data-testid="ade-card-head"]').boundingBox();
  expect(head?.height).toBe(44);

  const band = bandOf(page, 3);
  await expect(band.locator('[data-testid="ade-task-separator"]')).toHaveCount(0);
  const rects = await band
    .locator('[data-testid="ade-card"]')
    .evaluateAll((els) =>
      els.map((e) => e.getBoundingClientRect()).map((r) => ({ top: r.top, bottom: r.bottom })),
    );
  expect(rects.length).toBeGreaterThanOrEqual(2);
  expect((rects[1]?.top ?? 0) - (rects[0]?.bottom ?? 0)).toBe(8);
});

test('the task open in the panel is marked on its card, spans and branch rows', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const fgColor = 'rgb(212, 212, 216)'; // --kira-fg
  const marked = page.locator('[data-testid="ade-card"][aria-current="true"]');
  const frame = (loc: ReturnType<typeof card>) =>
    loc.evaluate((el) => {
      const c = getComputedStyle(el);
      return {
        widths: [c.borderTopWidth, c.borderRightWidth, c.borderBottomWidth, c.borderLeftWidth],
        color: c.borderTopColor,
        outline: c.outlineStyle,
      };
    });
  const unselected = await frame(card(page, 'T_push'));

  await card(page, 'T_search').locator('[data-testid="ade-card-head"]').click();
  await expect(card(page, 'T_search')).toHaveAttribute('aria-current', 'true');
  await expect(marked).toHaveCount(1);
  const searchFrame = await frame(card(page, 'T_search'));
  expect(searchFrame.widths).toEqual(unselected.widths);
  expect(searchFrame.widths).toEqual(['1px', '1px', '1px', '1px']);
  expect(searchFrame.outline).toBe('none');
  expect(searchFrame.color).toBe(fgColor);

  await card(page, 'T_push').locator('[data-testid="ade-card-head"]').click();
  await expect(card(page, 'T_push')).toHaveAttribute('aria-current', 'true');
  const searchAfter = await frame(card(page, 'T_search'));
  expect(searchAfter.outline).toBe('none');
  expect(searchAfter.widths).toEqual(['1px', '1px', '1px', '1px']);
  expect(searchAfter.color).toBe(bandOfTask('T_search').rest);
  await expect(card(page, 'T_search')).not.toHaveAttribute('aria-current', 'true');

  const row = card(page, 'T_push').locator('[data-testid="ade-branch-row"]').first();
  await row.click();
  await expect(card(page, 'T_push')).toHaveAttribute('aria-current', 'true');
  await expect(row).toHaveAttribute('data-selected', 'true');

  const span = page.locator('[data-testid="ade-span-row"]').first();
  const taskId = await span.getAttribute('data-task-id');
  await span.click();
  await expect(card(page, taskId ?? '')).toHaveAttribute('aria-current', 'true');
  await expect(span).toHaveAttribute('data-selected', 'true');
  const spanFrame = await span.evaluate((el) => {
    const c = getComputedStyle(el);
    return {
      widths: [c.borderTopWidth, c.borderRightWidth, c.borderBottomWidth, c.borderLeftWidth],
      outline: c.outlineStyle,
    };
  });
  expect(spanFrame.widths).toEqual(['1px', '1px', '1px', '1px']);
  expect(spanFrame.outline).toBe('none');
  await expect(span).toHaveCSS('border-top-color', fgColor);
});

test('pressing a card shows no ring, border or outline; keyboard focus still rings', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const focusColor = await page.evaluate(() => {
    const span = document.createElement('span');
    span.style.color = 'var(--kira-focus)';
    document.body.appendChild(span);
    const color = getComputedStyle(span).color;
    span.remove();
    return color;
  });
  const task = page.locator('[data-testid="ade-task"]').first();
  const cardEl = task.locator('[data-testid="ade-card"]');
  const head = task.locator('[data-testid="ade-card-head"]');
  const cardFrame = () =>
    cardEl.evaluate((el) => {
      const c = getComputedStyle(el);
      return {
        width: c.borderTopWidth,
        color: c.borderTopColor,
        outline: c.outlineStyle,
      };
    });
  const state = () =>
    task.evaluate((el) => {
      const h = el.querySelector('[data-testid="ade-card-head"]');
      return {
        shadow: getComputedStyle(el).boxShadow,
        outline: getComputedStyle(el).outlineStyle,
        headOutline: h ? getComputedStyle(h).outlineStyle : '',
        headVisible: h?.matches(':focus-visible') ?? false,
        ring: [...el.classList].some((c) => c.startsWith('ring-')),
      };
    });
  const expectQuiet = async () =>
    expect(await state()).toEqual({
      shadow: 'none',
      outline: 'none',
      headOutline: 'none',
      headVisible: false,
      ring: false,
    });

  const targets = [
    head,
    task.locator('[data-testid="ade-card-title"]'),
    task.locator('[data-testid="ade-branch-row"]').first(),
  ];
  await head.click();
  const before = await cardFrame();
  for (const target of targets) {
    await target.hover();
    await page.mouse.down();
    await expectQuiet();
    await page.mouse.up();
    await expectQuiet();
  }
  const after = await cardFrame();
  expect(after).toEqual(before);
  expect(after.width).toBe('1px');
  expect(after.outline).toBe('none');

  await page.keyboard.press('Tab');
  await head.focus();
  await expect(head).toBeFocused();
  const ring = await head.evaluate((el) => {
    const s = getComputedStyle(el);
    return { visible: el.matches(':focus-visible'), style: s.outlineStyle, color: s.outlineColor };
  });
  expect(ring).toEqual({ visible: true, style: 'solid', color: focusColor });
});

test('plan cards use colour only for the edge, head band, status, problems and the repo chip', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await expect(
    page.locator(
      '[data-testid="ade-card"] [data-testid="ade-tag"]:not([data-urgent])[class*="-solid"]',
    ),
  ).toHaveCount(0);
  await expect(card(page, 'T_search').locator('[data-testid="ade-step-label"]')).not.toHaveClass(
    /tone-amber|tone-green/,
  );
  const repoBadges = page.locator('[data-testid="ade-branch-repo"]');
  await expect(repoBadges.first()).toHaveClass(/\btext-fg\b/);
  await expect(repoBadges.first()).not.toHaveClass(/text-hue-/);
  expect(BAND_RGB).toContain(
    await repoBadges.first().evaluate((el) => getComputedStyle(el).backgroundColor),
  );
  await expect(page.locator('[data-testid="ade-branch-repo"][data-hue=""]')).toHaveCount(0);
});

test('the Plan scrolls inside the window instead of growing it', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 900 });
  const m = await page
    .locator('[data-testid="ade-plan"]')
    .evaluate((el) => ({ client: el.clientHeight, scroll: el.scrollHeight, win: innerHeight }));
  expect(m.client).toBeLessThan(m.win);
  expect(m.scroll).toBeGreaterThan(m.client);
});

test('the Plan has no top bar; Refresh all sits in the sticky header beside History', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const plan = page.locator('[data-testid="ade-plan"]');
  await expect(plan.locator('[data-slot="panel-header"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="ade-plan-header"]')).toHaveCount(0);
  const refresh = page.locator('[data-testid="ade-refresh-all"]');
  await expect(refresh).toBeVisible();
  const [history, button] = await Promise.all([
    page.locator('[data-testid="ade-load-history"]').boundingBox(),
    refresh.boundingBox(),
  ]);
  expect(Math.abs((history?.y ?? 0) - (button?.y ?? -99))).toBeLessThan(8);
  expect(button?.x ?? 0).toBeGreaterThan(history?.x ?? 0);
});

test('a branch row shows its own progress under the name', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const row = page.locator('[data-testid="ade-branch-row"][data-branch-id="b_meter"]');
  await expect(row.locator('[data-testid="ade-branch-prog"]')).toHaveText('Implement');
  await expect(
    page.locator(
      '[data-testid="ade-branch-row"][data-branch-id="b_cart"] [data-testid="ade-branch-prog"]',
    ),
  ).toHaveText('Release · failed');
});

test('line 2 shows merged and deployed chips with stale in amber and tooltips', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const cart = page.locator('[data-testid="ade-branch-row"][data-branch-id="b_cart"]').first();
  await expect(cart.locator('[data-testid="ade-branch-merged"]')).toHaveText(['dev ✓']);
  await expect(cart.locator('[data-testid="ade-branch-deployed"]')).toHaveText([
    '▲staging ✓',
    '▲prod ✓',
  ]);
  const auth = page.locator('[data-testid="ade-branch-row"][data-branch-id="b_auth"]').first();
  const stale = auth.locator('[data-testid="ade-branch-merged"]');
  await expect(stale).toHaveText('dev ⚠');
  await expect(stale).toHaveCSS('color', 'rgb(219, 175, 113)');
  await auth.locator('[data-testid="ade-branch-line2"]').hover();
  await expect(
    page
      .locator('[data-testid="ade-branch-tip"]')
      .getByText('stale in develop: 2 commits since it was merged')
      .first(),
  ).toBeVisible();
});

test('branch tooltip shows plan colours', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page
    .locator(
      '[data-testid="ade-branch-row"][data-branch-id="b_search"] [data-testid="ade-branch-name"]',
    )
    .first()
    .hover();
  const tip = page.locator('[data-testid="ade-branch-tip"]');
  await expect(tip).toBeVisible();
  await expect(tip.locator('[data-testid="ade-chip"]').first()).toBeVisible();
  await expect(tip.locator('[data-var="base"]').first()).toBeVisible();
  const list = tip.locator('[data-slot="key-value-list"]');
  await expect(list).toHaveAttribute('data-density', 'compact');
  await expect(list).toHaveCSS('row-gap', '2px');
});

function boardWithStates(phase: 'before' | 'after'): BoardFx {
  const board = adeFixture<BoardFx>('board');
  const state = (name: string, id: string) => ({
    ...contract<Record<string, unknown>>('ade-board', `AdeTaskService.Board#repo-${name}-${phase}`),
    codeRepoId: id,
    ...(phase === 'after' && name === 'tracked' ? { lastFetchAt: FIXED_NOW - 30_000 } : {}),
  });
  board.repos = board.repos.map((r) =>
    r.codeRepoId === 'repo-api'
      ? (state('tracked', 'repo-api') as typeof r)
      : r.codeRepoId === 'repo-mobile'
        ? (state('noremote', 'repo-mobile') as typeof r)
        : r,
  );
  return board;
}

test('contract: Refresh all sends both repos and a repo without a remote raises no error', async ({
  relaunch,
}) => {
  const refresh = (name: string, id: string) => ({
    ...contract<Record<string, unknown>>('ade-board', `AdeTaskService.Refresh#${name}`),
    codeRepoId: id,
  });
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWithStates('after') },
    {
      channel: IPC.adeTaskRefresh,
      response: { repos: [refresh('tracked', 'repo-api'), refresh('noremote', 'repo-mobile')] },
    },
  ]);
  await page.locator('[data-testid="ade-refresh-all"]').click();
  await expect
    .poll(() => control.log().filter((e) => e.channel === IPC.adeTaskRefresh))
    .toHaveLength(1);
  expect(control.log().find((e) => e.channel === IPC.adeTaskRefresh)?.args).toEqual({
    codeRepoIds: boardWithStates('after').repos.map((r) => r.codeRepoId),
  });
  await expect(page.locator('[data-sonner-toast]')).toHaveCount(0);
});

test('today has no band tint; its heading rule is a subtle grey that differs from other days', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  const today = page.locator('[data-testid="ade-day-band"][data-today="true"]');
  await expect(today).toHaveCount(1);
  const ruleColor = (band: import('@playwright/test').Locator) =>
    band
      .locator('[data-testid="ade-band-head"] > span[aria-hidden="true"]')
      .evaluate((el) => getComputedStyle(el).backgroundColor);
  const other = page.locator('[data-testid="ade-day-band"]:not([data-today])').first();
  const todayRule = await ruleColor(today);
  const otherRule = await ruleColor(other);
  expect(todayRule).not.toBe(otherRule);
  const bg = (band: import('@playwright/test').Locator) =>
    band.evaluate((el) => getComputedStyle(el).backgroundColor);
  expect(await bg(today)).toBe('rgba(0, 0, 0, 0)');
  expect(await bg(other)).toBe('rgba(0, 0, 0, 0)');
  expect(
    await today
      .locator('[data-testid="ade-band-label"]')
      .evaluate((el) => getComputedStyle(el).backgroundColor),
  ).toBe('rgba(0, 0, 0, 0)');
  const rgb = (c: string) => {
    const n = (c.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return c.startsWith('color(') ? n.map((v) => v * 255) : n;
  };
  const [r = 0, g = 0, b = 0] = rgb(todayRule);
  expect(Math.max(r, g, b) - Math.min(r, g, b)).toBeLessThanOrEqual(12);
  const lum = (c: string) => {
    const [x = 0, y = 0, z = 0] = rgb(c);
    return 0.2126 * x + 0.7152 * y + 0.0722 * z;
  };
  expect(lum(todayRule)).toBeGreaterThan(lum(otherRule));
});

test("each day has a left bar from its heading to its last row; today's is wider and lighter", async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 2400 });
  const bands = page.locator('[data-testid="ade-day-band"]');
  const count = await bands.count();
  expect(count).toBeGreaterThan(2);
  const info = await bands.evaluateAll((els) =>
    els.map((el) => {
      const b = el.getBoundingClientRect();
      const bars = el.querySelectorAll(':scope > [data-testid="ade-day-bar"]');
      const bar = bars[0]?.getBoundingClientRect();
      const cs = bars[0] ? getComputedStyle(bars[0]) : null;
      const rows = [
        ...el.querySelectorAll('[data-testid="ade-card"], [data-testid="ade-span-row"]'),
      ];
      const rule = el.querySelector('[data-testid="ade-band-head"] > span[aria-hidden="true"]');
      return {
        key: (el as HTMLElement).dataset.adeDay,
        today: (el as HTMLElement).dataset.today === 'true',
        band: { x: b.x, y: b.y, bottom: b.bottom },
        bars: bars.length,
        bar: bar ? { x: bar.x, y: bar.y, w: bar.width, bottom: bar.bottom } : null,
        radius: cs ? Number.parseFloat(cs.borderTopLeftRadius) : 0,
        width: cs?.width,
        color: cs?.backgroundColor,
        rule: rule ? getComputedStyle(rule).backgroundColor : '',
        headMid: (() => {
          const h = el.querySelector('[data-testid="ade-band-head"]')?.getBoundingClientRect();
          return h ? h.y + h.height / 2 : 0;
        })(),
        lastRow: rows.length ? Math.max(...rows.map((r) => r.getBoundingClientRect().bottom)) : 0,
        bg: getComputedStyle(el).backgroundColor,
      };
    }),
  );
  const days = info.filter((i) => i.key !== '9999');
  for (const i of info.filter((x) => x.key === '9999')) expect(i.bars).toBe(0);
  for (const [n, d] of days.entries()) {
    expect(d.bars).toBe(1);
    const bar = d.bar;
    if (!bar) throw new Error('bar missing');
    expect(bar.x + bar.w).toBeLessThanOrEqual(d.band.x);
    expect(bar.x).toBeGreaterThanOrEqual(d.band.x - 16);
    expect(Math.abs(bar.y - (d.band.y + 4))).toBeLessThanOrEqual(1);
    expect(Math.abs(bar.bottom - (d.band.bottom - 4))).toBeLessThanOrEqual(1);
    expect(d.headMid).toBeGreaterThan(bar.y);
    if (d.lastRow) expect(d.lastRow).toBeLessThanOrEqual(bar.bottom);
    expect(d.radius).toBeGreaterThanOrEqual(bar.w / 2);
    const next = days[n + 1]?.bar;
    if (next) expect(bar.bottom).toBeLessThan(next.y);
  }
  const today = days.find((d) => d.today);
  const other = days.find((d) => !d.today);
  if (!today || !other) throw new Error('bands missing');
  expect(today.width).toBe('3px');
  expect(other.width).toBe('2px');
  expect(today.color).not.toBe(other.color);
  expect(today.color).toBe(today.rule);
  const rgb = (c: string) => {
    const n = (c.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    return c.startsWith('color(') ? n.map((v) => v * 255) : n;
  };
  const lum = (c: string) => {
    const [x = 0, y = 0, z = 0] = rgb(c);
    return 0.2126 * x + 0.7152 * y + 0.0722 * z;
  };
  expect(lum(today.color ?? '')).toBeGreaterThan(lum(other.color ?? ''));
  for (const d of info) expect(d.bg).toBe('rgba(0, 0, 0, 0)');
});

test('the timeline has no date gutter and each date shows once', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const gutters = await page.locator('[data-testid="ade-plan"] *').evaluateAll(
    (els) =>
      els.filter((e) => {
        const cs = getComputedStyle(e);
        return cs.width === '60px' && cs.borderRightWidth === '2px';
      }).length,
  );
  expect(gutters).toBe(0);
  const band = bandOf(page, 0);
  const inset = await band.evaluate((el) => {
    const c = el.querySelector('[data-testid="ade-card"]');
    return c ? c.getBoundingClientRect().x - el.getBoundingClientRect().x : null;
  });
  expect(inset).not.toBeNull();
  expect(inset ?? 99).toBeLessThanOrEqual(8);
  const bands = page.locator('[data-testid="ade-day-band"]');
  const count = await bands.count();
  expect(count).toBeGreaterThan(1);
  for (let i = 0; i < count; i++)
    await expect(bands.nth(i).locator('[data-testid="ade-band-label"]')).toHaveCount(1);
  const labels = await page.locator('[data-testid="ade-band-label"]').allInnerTexts();
  expect(labels).toHaveLength(count);
  expect(new Set(labels).size).toBe(labels.length);
});

test("dropping on an empty day's heading moves the task there", async ({ relaunch }) => {
  const board = adeFixture<BoardFx>('board');
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1440, height: 2400 });
  await expect(bandOf(page, 4).locator('[data-testid="ade-card"]')).toHaveCount(0);
  await dragCardToBand(page, 'T_deps', 4, 'ade-band-head');

  const calls = () => control.log().filter((e) => e.channel === IPC.adeTaskSetPlan);
  await expect.poll(() => calls().length).toBe(1);
  expect(calls()[0]?.args).toEqual({
    orderRev: board.plan.orderRev,
    order: [...board.plan.order.filter((id) => id !== 'T_deps'), 'T_deps'],
    days: { T_deps: '2026-09-26' },
  });
});

// Backend half: adeflow TestSetPlanStale. A stale order is refused; the UI shows the conflict text.
test('a refused stale plan write shows the conflict text and keeps the plan', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSetPlan,
      error: {
        code: 'conflict',
        message: 'The plan changed in another window. Refresh it and move the task again.',
      },
    },
  ]);
  await page.setViewportSize({ width: 1440, height: 2400 });
  await dragCardToBand(page, 'T_deps', 6);
  await expect(page.locator('[data-testid="ade-plan-error"]')).toContainText('plan changed');
  const sent = control.log().filter((e) => e.channel === IPC.adeTaskSetPlan);
  expect(sent[0]?.args).toMatchObject({ orderRev: 'rev-1' });
});
