import { expect, style, test, type UiLocator, type UiPage } from './fixtures';
import { type AdeBoardFx, adeBoard, adeFixture, menuItem as item, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// The Plan card's icon row: tag and step action in the head line, tag and up to two actions per
// branch row.

const task = (id: string) => `[data-testid="ade-task"][data-task-id="${id}"]`;
const row = (id: string) => `[data-testid="ade-branch-row"][data-branch-id="${id}"]`;
const fixItem = (page: UiPage) => page.locator('[data-testid^="menu-item-ade-fix-"]').first();

type Edit = (b: AdeBoardFx) => void;

const pendingBase: Edit = (b) => {
  const auth = b.branches.find((x) => x.id === 'b_auth') as Record<string, unknown>;
  auth.base = 'develop';
  auth.basePendingFrom = 'main';
};

const queueable: Edit = (b) => {
  pendingBase(b);
  (b.pairs as unknown[]).push({
    a: 'b_authui',
    b: 'b_sara',
    shared: ['src/payments/client.ts'],
    conflicts: ['src/payments/client.ts'],
  });
};

async function open(relaunch: Parameters<typeof openPlan>[0], edit: Edit) {
  const board = adeBoard(edit);
  return openPlan(relaunch, [{ channel: IPC.adeTaskBoard, response: board }]);
}

/** Left edge of the PR slot, read by position: the grid cell has no mark of its own. */
const prSlotLeft = async (row: UiLocator) =>
  (await row.locator(t('ade-branch-pr-slot')).boundingBox())?.x;

test('the left action column is gone', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator(t('ade-task'))).not.toHaveCount(0);
  await expect(page.locator(t('ade-task-cells'))).toHaveCount(0);
  await expect(page.locator(t('ade-action-cell'))).toHaveCount(0);
});

test('the task tag is an icon in the head line', async ({ relaunch }) => {
  const sessions = adeFixture<{ sessions: { id: string }[] }>('sessions');
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSessions,
      response: { ...sessions, sessions: sessions.sessions.filter((s) => s.id !== '9ab0') },
    },
  ]);
  const head = page.locator(`${task('T_auth')} ${t('ade-card-head')}`);
  await expect(head.locator(t('ade-status-cell'))).toHaveCount(1);
  const ids = await Promise.all(
    (await head.locator('[data-testid]').all()).map((e) => e.getAttribute('data-testid')),
  );
  const order = { tag: ids.indexOf('ade-status-cell'), meta: ids.indexOf('ade-card-meta') };
  expect(order.tag).toBeGreaterThanOrEqual(0);
  expect(order.tag).toBeLessThan(order.meta);
});

test('each branch row has one tag; kinds map to glyphs and urgent ones are solid', async ({
  relaunch,
}) => {
  const { window: page } = await open(relaunch, pendingBase);
  await page.locator(t('ade-load-all')).click();
  const rows = page.locator(t('ade-branch-row'));
  const n = await rows.count();
  for (let i = 0; i < n; i++) {
    const prMerged = await rows
      .nth(i)
      .locator(`${t('ade-branch-pr')}[data-pr-state="merged"]`)
      .count();
    await expect(rows.nth(i).locator(t('ade-tag'))).toHaveCount(prMerged ? 0 : 1);
  }
  const tags: { kind: string; icon: string; urgent: boolean; solid: boolean }[] = [];
  for (const e of await page.locator(`${t('ade-branch-row')} ${t('ade-tag')}`).all()) {
    // A colour reads off what is painted, so the tag is on screen first.
    await e.scrollIntoViewIfNeeded();
    tags.push({
      kind: (await e.getAttribute('data-kind')) ?? '',
      icon: (await e.getAttribute('data-icon')) ?? '',
      urgent: (await e.getAttribute('data-urgent')) !== null,
      solid: (await style(e, 'background-color')) !== 'rgba(0, 0, 0, 0)',
    });
  }
  const conflictFamily = new Set(['conflict', 'rebaseConflicts', 'reviewConflict']);
  const byIcon = new Map<string, Set<string>>();
  for (const x of tags) {
    const k = conflictFamily.has(x.kind) ? 'conflict' : x.kind;
    byIcon.set(x.icon, (byIcon.get(x.icon) ?? new Set()).add(k));
    expect(x.solid).toBe(x.urgent);
  }
  for (const kinds of byIcon.values()) expect(kinds.size).toBe(1);
  expect(tags.some((x) => x.urgent)).toBe(true);
  expect(tags.some((x) => !x.urgent)).toBe(true);
  const searchTag = page.locator(`${row('b_search')} ${t('ade-tag')}`).first();
  await searchTag.scrollIntoViewIfNeeded();
  await expect(searchTag).toBeVisible();
});

test('a pending-base row shows the tag and one action', async ({ relaunch }) => {
  const { window: page } = await open(relaunch, pendingBase);
  const r = page.locator(row('b_auth'));
  await expect(r.locator(t('ade-tag'))).toHaveAttribute('data-kind', 'rebasePending');
  const cluster = r.locator(`${t('ade-tag')}, [data-testid^="ade-rebase"]`);
  await expect(cluster).toHaveCount(2);
});

test('state glyphs and danger actions stay visible; the action cluster shows on hover or keyboard focus', async ({
  relaunch,
}) => {
  const { window: page } = await open(relaunch, queueable);
  await page.mouse.move(0, 0);
  const r = page.locator(row('b_auth'));
  const head = page.locator(`${task('T_auth')} ${t('ade-card-head')}`);
  const danger = page.locator(`${row('b_authui')} ${t('ade-queue-after')}`);
  const idleVisible = [r.locator(t('ade-tag')), danger];
  for (const el of idleVisible) {
    await expect(el).toBeVisible();
    expect(await style(el, 'opacity')).toBe('1');
  }
  const rowCluster = r.locator(t('ade-task-branch-menu'));
  const headCluster = head.locator(t('ade-card-add'));
  await expect(rowCluster).toBeHidden();
  await expect(headCluster).toBeHidden();

  await r.hover();
  await expect(rowCluster).toBeVisible();
  await head.hover();
  await expect(headCluster).toBeVisible();
  await expect(rowCluster).toBeHidden();

  await page.mouse.move(0, 0);
  await expect(headCluster).toBeHidden();
  await head.click();
  await page.mouse.move(0, 0);
  await expect(headCluster).toBeHidden();
  for (const el of idleVisible) await expect(el).toBeVisible();

  await page.keyboard.press('Tab');
  await head.focus();
  await expect(head).toBeFocused();
  await expect(headCluster).toBeVisible();
  await expect(page.locator(`${t('ade-plan')} ${t('ade-card-more')}`)).toHaveCount(0);
  await expect(page.locator(`${t('ade-plan')} ${t('ade-branch-more')}`)).toHaveCount(0);
});

test('hover actions sit right', async ({ relaunch }) => {
  const { window: page } = await open(relaunch, pendingBase);
  const head = page.locator(`${task('T_auth')} ${t('ade-card-head')}`);
  const titleBefore = await head.locator(t('ade-card-title')).boundingBox();
  await head.hover();
  const actions = head.locator(t('ade-card-actions'));
  await expect(actions).toBeVisible();
  const title = await head.locator(t('ade-card-title')).boundingBox();
  const headBox = await head.boundingBox();
  const box = await actions.boundingBox();
  if (!title || !headBox || !box) throw new Error('no box');
  // The cluster overlays the end of the title cell, inside the head.
  expect(box.x + box.width).toBeLessThanOrEqual(headBox.x + headBox.width + 1);
  expect(title).toEqual(titleBefore);

  const r = page.locator(row('b_auth'));
  const nameBefore = await r.locator(t('ade-branch-name')).boundingBox();
  await r.hover();
  const rowActions = r.locator(t('ade-branch-actions'));
  await expect(rowActions).toBeVisible();
  const name = await r.locator(t('ade-branch-name')).boundingBox();
  const rb = await rowActions.boundingBox();
  // Left edge of the PR slot, the first fixed column right of the text.
  const prSlotX = await prSlotLeft(r);
  if (!name || !rb || prSlotX === undefined) throw new Error('no box');
  expect(rb.x + rb.width).toBeLessThanOrEqual(prSlotX + 1);
  expect(name).toEqual(nameBefore);
});

test('Shift+F10 on a focused row opens the row menu', async ({ relaunch }) => {
  const { window: page } = await open(relaunch, pendingBase);
  await page.locator(row('b_auth')).focus();
  await page.keyboard.press('Shift+F10');
  await expect(fixItem(page)).toBeVisible();
});

test('right-click on the status text or a branch tag opens the matching menu', async ({
  relaunch,
}) => {
  const { window: page } = await open(relaunch, pendingBase);
  await page
    .locator(`${task('T_auth')} ${t('ade-card-head')} ${t('ade-status-cell')}`)
    .click({ button: 'right' });
  await expect(page.locator(item('ade-task-copy'))).toBeVisible();
  await page.keyboard.press('Escape');
  await page.locator(`${row('b_auth')} ${t('ade-tag')}`).click({ button: 'right' });
  await expect(fixItem(page)).toBeVisible();
  await expect(page.locator(item('ade-task-copy'))).toHaveCount(0);
});
