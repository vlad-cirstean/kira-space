import { defaultLayout } from '@shared/domain/layout';
import { sortableHover } from '@workbench/testing/ui/drag';
import { expect, scroll, test, type UiPage } from './fixtures';
import { openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// The Later tab: Later and Backlog sections; drag to reorder or switch. Contract ade-shelf. Backend
// half: adeflow TestShelves.

type Json = Record<string, unknown>;
const board = () =>
  contract<Json & { tasks: { id: string; title: string }[] }>(
    'ade-shelf',
    'AdeTaskService.Board#shelves',
  );
const idOf = (title: string): string => {
  const task = board().tasks.find((x) => x.title === title);
  if (!task) throw new Error(`contract has no task ${title}`);
  return task.id;
};
const BOARD: ControlSnapshot = { channel: IPC.adeTaskBoard, response: board() };

const row = (page: UiPage, title: string) =>
  page.locator(`${t('ade-shelf-row')}[data-task-id="${idOf(title)}"]`);
const titles = (page: UiPage, shelf: 'later' | 'backlog') =>
  page.locator(`${t(`ade-shelf-${shelf}`)} ${t('ade-shelf-title')}`).allInnerTexts();

async function openLater(
  relaunch: Parameters<typeof openPlan>[0],
  extra: readonly ControlSnapshot[] = [],
) {
  const app = await openPlan(relaunch, [BOARD, ...extra]);
  await app.window.locator(t('ade-tab-later')).click();
  await app.window.locator(t('ade-later')).waitFor();
  return app;
}

type Box = { x: number; y: number; width: number; height: number };
async function dragOnto(page: UiPage, from: string, onto: string, frac: number): Promise<void> {
  const src = (await row(page, from).boundingBox()) as Box;
  const dst = (await row(page, onto).boundingBox()) as Box;
  const home = { x: src.x + src.width / 2, y: src.y + src.height / 2 };
  const end = { x: dst.x + dst.width / 2, y: dst.y + dst.height * frac };
  await sortableHover(page, home, end);
  await page.mouse.up();
}

test('contract: tabs read Later, Plan with no count', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [BOARD]);
  const order = await page.locator('[role="tab"]').allInnerTexts();
  expect(order.slice(0, 2).map((x) => x.replace(/\d+$/, '').trim())).toEqual(['Later', 'Plan']);
  await expect(page.locator(t('ade-tab-backlog'))).toHaveCount(0);
  await expect(page.locator(t('ade-backlog-count'))).toHaveCount(0);
});

test('contract: Later and Backlog sections list their tasks, no reorder arrows', async ({
  relaunch,
}) => {
  const { window: page } = await openLater(relaunch);
  expect(await titles(page, 'later')).toEqual(['planned', 'one']);
  expect(await titles(page, 'backlog')).toEqual(['two']);
  await expect(page.locator(t('ade-backlog-up'))).toHaveCount(0);
  await expect(page.locator(t('ade-backlog-down'))).toHaveCount(0);
  await expect(page.locator(t('ade-shelf-row')).first()).toHaveAttribute('data-selected', 'true');
});

test('the Jira key sits right of the title column at the estimate whatever the title length', async ({
  relaunch,
}) => {
  const keyed = board();
  const long =
    'A very long shelf title that runs well past the middle of the row so the key must not follow it';
  for (const [title, jiraKey, est] of [
    ['planned', 'WEB-1', '2h'],
    ['one', 'PROJECTNAME-12345', '1d'],
  ] as const) {
    const task = keyed.tasks.find((x) => x.title === title) as unknown as Record<string, unknown>;
    Object.assign(task, {
      title: title === 'one' ? long : title,
      est,
      jira: {
        key: jiraKey,
        url: `https://acme.atlassian.net/browse/${jiraKey}`,
        face: {
          host: 'acme.atlassian.net',
          hostKind: 'web',
          mono: true,
          primary: jiraKey,
          secondary: '',
        },
      },
    });
  }
  const widened = {
    ...defaultLayout,
    panel: { ...defaultLayout.panel, ade: { width: 340, sideOpen: false, sideWidth: 0 } },
  };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: keyed },
    { channel: IPC.layoutGetAll, response: widened },
  ]);
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.locator(t('ade-tab-later')).click();
  await page.locator(t('ade-later')).waitFor();
  const rows = page.locator(`${t('ade-shelf-later')} ${t('ade-shelf-row')}`);
  await expect(rows).toHaveCount(2);
  const geos = [];
  for (const i of [0, 1]) {
    const r = rows.nth(i);
    const key = r.locator(t('ade-task-key'));
    const title = await r.locator(t('ade-shelf-title')).boundingBox();
    const keyBox = await key.boundingBox();
    const est = await r.locator(t('ade-card-est')).first().boundingBox();
    if (!title || !keyBox || !est) throw new Error('row boxes missing');
    const { clientWidth, width } = await scroll(key).read();
    geos.push({ title, key: keyBox, est, clientWidth, width });
    await expect(r.locator(`${t('ade-shelf-title')} ${t('ade-task-key')}`)).toHaveCount(0);
  }
  for (const { title, key, est, clientWidth, width } of geos) {
    expect(width).toBeLessThanOrEqual(clientWidth);
    expect(title.x + title.width).toBeLessThanOrEqual(key.x + 1);
    expect(key.x + key.width).toBeLessThanOrEqual(est.x + 1);
  }
  // The key hugs the estimate chip, so the title length never moves it.
  for (const { key, est } of geos) {
    expect(Math.abs(est.x - (key.x + key.width) - 8)).toBeLessThanOrEqual(1);
  }
});

test('contract: selecting a row opens its panel', async ({ relaunch }) => {
  const { window: page } = await openLater(relaunch);
  await row(page, 'one').click();
  await expect(row(page, 'one')).toHaveAttribute('data-selected', 'true');
  await expect(page.locator(t('ade-panel'))).toBeVisible();
  await expect(page.locator(t('ade-panel-title'))).toHaveValue('one');
  await page.locator(t('ade-panel-more')).click();
  await expect(page.locator(t('menu-item-ade-task-backlog'))).toBeVisible();
  await page.keyboard.press('Escape');
  await row(page, 'two').click();
  await page.locator(t('ade-panel-more')).click();
  await expect(page.locator(t('menu-item-ade-task-later'))).toBeVisible();
});

test('contract: dragging within Later sends ShelveTask before the drop target', async ({
  relaunch,
}) => {
  const { window: page, control } = await openLater(relaunch);
  await dragOnto(page, 'one', 'planned', 0.25);
  await expect.poll(() => calls(control, IPC.adeTaskShelveTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskShelveTask)[0]?.args).toEqual({
    taskId: idOf('one'),
    shelf: 'later',
    beforeId: idOf('planned'),
  });
});

test('contract: dragging into Backlog sends ShelveTask for that shelf', async ({ relaunch }) => {
  const { window: page, control } = await openLater(relaunch);
  await dragOnto(page, 'planned', 'two', 0.25);
  await expect.poll(() => calls(control, IPC.adeTaskShelveTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskShelveTask)[0]?.args).toEqual({
    taskId: idOf('planned'),
    shelf: 'backlog',
    beforeId: idOf('two'),
  });
});

test('contract: Alt+Up and Alt+Down move a row within its shelf', async ({ relaunch }) => {
  const { window: page, control } = await openLater(relaunch);
  const shelved = () => calls(control, IPC.adeTaskShelveTask).map((c) => c.args);
  await row(page, 'one').press('Alt+ArrowUp');
  await expect
    .poll(shelved)
    .toEqual([{ taskId: idOf('one'), shelf: 'later', beforeId: idOf('planned') }]);
  // The ends of a shelf stay put, and a move never crosses to the other shelf.
  await row(page, 'two').press('Alt+ArrowUp');
  await row(page, 'two').press('Alt+ArrowDown');
  await row(page, 'planned').press('Alt+ArrowDown');
  await expect.poll(shelved).toHaveLength(2);
  expect(shelved()[1]).toEqual({ taskId: idOf('planned'), shelf: 'later', beforeId: '' });
});

test('contract: Enter opens a shelf row and Shift+F10 its menu', async ({ relaunch }) => {
  const { window: page } = await openLater(relaunch);
  await row(page, 'one').press('Enter');
  await expect(row(page, 'one')).toHaveAttribute('data-selected', 'true');
  await row(page, 'one').press('Shift+F10');
  await expect(page.locator(t('menu-item-ade-task-backlog'))).toBeVisible();
});

test('contract: the menu offers Move to backlog right above Archive', async ({ relaunch }) => {
  const { window: page, control } = await openLater(relaunch);
  await row(page, 'one').click({ button: 'right' });
  const items = await Promise.all(
    (await page.locator(`${t('context-menu')} [role="menuitem"]`).all()).map((el) =>
      el.getAttribute('data-testid'),
    ),
  );
  const at = items.indexOf('menu-item-ade-task-backlog');
  expect(at).toBeGreaterThan(-1);
  expect(items[at + 1]).toBe('menu-item-ade-task-archive');
  await page.locator(t('menu-item-ade-task-backlog')).click();
  await expect.poll(() => calls(control, IPC.adeTaskShelveTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskShelveTask)[0]?.args).toEqual({
    taskId: idOf('one'),
    shelf: 'backlog',
    beforeId: idOf('two'),
  });
});

test('contract: a Backlog task moves to Later from the panel menu', async ({ relaunch }) => {
  const { window: page, control } = await openLater(relaunch);
  await row(page, 'two').click();
  await page.locator(t('ade-panel-more')).click();
  await page.locator(t('menu-item-ade-task-later')).click();
  await expect.poll(() => calls(control, IPC.adeTaskShelveTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskShelveTask)[0]?.args).toEqual({
    taskId: idOf('two'),
    shelf: 'later',
    beforeId: idOf('planned'),
  });
});

test('contract: quick add sends CaptureTask', async ({ relaunch }) => {
  const { window: page, control } = await openLater(relaunch);
  const input = page.locator(t('ade-capture'));
  await input.fill('Ship the changelog');
  await input.press('Enter');
  await expect.poll(() => calls(control, IPC.adeTaskCaptureTask)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskCaptureTask)[0]?.args).toEqual({
    title: 'Ship the changelog',
    day: null,
  });
});

test('an empty shelf says where to drag', async ({ relaunch }) => {
  const empty = { ...board(), plan: { ...(board().plan as Json), backlog: [] } };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: empty },
  ]);
  await page.locator(t('ade-tab-later')).click();
  await expect(page.getByText('Nothing on the backlog yet. Drag tasks here')).toBeVisible();
  expect(await titles(page, 'backlog')).toEqual([]);
});
