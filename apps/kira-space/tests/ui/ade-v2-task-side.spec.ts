import { defaultLayout } from '@shared/domain/layout';
import { expect, part, scroll, settle, test, type UiLocator, type UiPage } from './fixtures';
import {
  adeBoardSnapshot,
  adeFixture,
  crowdedDetails,
  openPlan,
  openSessions,
  selectTask,
  sessionsWithReply,
  sideAt,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { token } from './support/drawn';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The task pane: sessions as the body, Details and Activity in a side panel that hides, resizes,
// and on a narrow window takes the body's place.

type Snapshots = Parameters<typeof openPlan>[1];

const side = (page: UiPage) => page.locator(t('ade-task-side'));
const toggle = (page: UiPage) => page.locator(t('ade-side-toggle'));
const sessionsBody = (page: UiPage) => page.locator(t('ade-sessions-tab'));

const layoutWith = (ade: Partial<typeof defaultLayout.panel.ade>) => ({
  channel: IPC.layoutGetAll,
  response: {
    ...defaultLayout,
    panel: { ...defaultLayout.panel, ade: { ...defaultLayout.panel.ade, ...ade } },
  },
});

const adeWrites = (control: Parameters<typeof calls>[0]) =>
  calls(control, IPC.layoutSet).filter((e) => JSON.stringify(e.args).includes('"ade"'));

async function box(
  el: UiLocator,
): Promise<{ x: number; y: number; width: number; height: number }> {
  const found = await el.boundingBox();
  if (!found) throw new Error('no box');
  return found;
}

const stoppedOnly = () => {
  const fx = adeFixture<{ sessions: { taskId: string }[] }>('sessions');
  return {
    channel: IPC.adeTaskSessions,
    response: {
      sessions: fx.sessions.map((s) => (s.taskId === 'T_bill' ? { ...s, state: 'stopped' } : s)),
    },
  };
};

const claim = contract<{ data: string; end: number }>('agent-claim', 'TerminalService.Claim');

const reattached: NonNullable<Snapshots>[number][] = [
  {
    channel: IPC.adeTaskSessions,
    response: {
      sessions: adeFixture<{ sessions: { id: string }[] }>('sessions').sessions.map((s) =>
        s.id === 'b1c2' ? { ...s, terminalId: 'term-b1c2' } : s,
      ),
    },
  },
  { channel: IPC.terminalClaim, response: claim },
  { channel: IPC.terminalWrite, response: null },
];

test('the toggle hides and shows the side, writing only that', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await selectTask(page, 'T_bill');
  await expect(side(page)).toBeVisible();
  const wide = (await box(sessionsBody(page))).width;

  await toggle(page).click();
  await expect(side(page)).toHaveCount(0);
  await expect.poll(async () => (await box(sessionsBody(page))).width).toBeGreaterThanOrEqual(wide);
  await expect.poll(() => adeWrites(control).length).toBe(1);
  expect(adeWrites(control)[0]?.args).toEqual({ patch: { panel: { ade: { sideOpen: false } } } });

  await toggle(page).click();
  await expect(side(page)).toBeVisible();
  await expect.poll(() => adeWrites(control).length).toBe(2);
  expect(adeWrites(control)[1]?.args).toEqual({ patch: { panel: { ade: { sideOpen: true } } } });
});

test('a side stored hidden opens hidden and reads nothing for it', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [layoutWith({ sideOpen: false })]);
  await selectTask(page, 'T_bill');
  await expect(sessionsBody(page)).toBeVisible();
  await expect(side(page)).toHaveCount(0);
  await settle(page, 'a hidden side must not read its panels', 800);
  expect(calls(control, IPC.adeTaskArtifacts)).toHaveLength(0);
  expect(calls(control, IPC.adeTaskTimeline)).toHaveLength(0);
});

test('the shortcut toggles the side from the terminal and sends it nothing', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, reattached);
  await openSessions(page, 'T_bill');
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await page.locator(part('terminal-input')).focus();
  await page.keyboard.press('ControlOrMeta+Alt+b');
  await expect(side(page)).toHaveCount(0);
  await page.keyboard.press('ControlOrMeta+Alt+b');
  await expect(side(page)).toBeVisible();
  await settle(page, 'the chord must not reach the terminal', 400);
  expect(calls(control, IPC.terminalWrite)).toHaveLength(0);
});

test('the side divider drags and takes arrows, clamped at 300 and 480', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await selectTask(page, 'T_bill');
  const handle = page.locator(t('ade-side-resize-handle'));
  await expect(handle).toHaveAttribute('aria-valuenow', '320');
  const stored = () =>
    adeWrites(control).map(
      (e) => (e.args as { patch: { panel: { ade: { sideWidth?: number } } } }).patch.panel.ade,
    );
  const drag = async (dx: number) => {
    const at = await box(handle);
    const x = at.x + at.width / 2;
    const y = at.y + 100;
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + dx, y, { steps: 6 });
    await page.mouse.up();
  };

  await drag(-400);
  await expect.poll(() => stored().at(-1)).toEqual({ sideWidth: 480 });
  await expect.poll(async () => Math.round((await box(side(page))).width)).toBe(480);
  await drag(500);
  await expect.poll(() => stored().at(-1)).toEqual({ sideWidth: 300 });

  await handle.focus();
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => stored().at(-1)?.sideWidth ?? 0).toBeGreaterThan(300);
});

test('at 1024 the list, sessions and side all fit', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1024, height: 800 });
  await selectTask(page, 'T_bill');
  await expect(side(page)).toBeVisible();
  await expect(sessionsBody(page)).toBeVisible();
  const [list, sessions, aside] = await Promise.all([
    box(page.locator(t('ade-plan'))),
    box(sessionsBody(page)),
    box(side(page)),
  ]);
  expect(list.width).toBeGreaterThanOrEqual(360);
  expect(sessions.x).toBeGreaterThanOrEqual(list.x + list.width - 1);
  expect(aside.x + aside.width).toBeLessThanOrEqual(1025);
  expect(adeWrites(control)).toHaveLength(0);
});

test('at 900 the side takes the body place and nothing is stored', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithReply('ok') },
  ]);
  await page.setViewportSize({ width: 900, height: 800 });
  await selectTask(page, 'T_bill');
  await expect(sessionsBody(page)).toBeVisible();
  await expect(side(page)).toHaveCount(0);

  await toggle(page).click();
  await expect(side(page)).toBeVisible();
  await expect(sessionsBody(page)).toHaveCount(0);
  await toggle(page).click();
  await expect(sessionsBody(page)).toBeVisible();

  // Picking a session from the card brings the sessions back.
  await toggle(page).click();
  await expect(side(page)).toBeVisible();
  await page.locator(`${t('ade-card')}[data-task-id="T_bill"] ${t('ade-card-sessions')}`).click();
  await expect(sessionsBody(page)).toBeVisible();
  await expect(side(page)).toHaveCount(0);

  await toggle(page).click();
  await selectTask(page, 'T_cart');
  await expect(sessionsBody(page)).toBeVisible();
  await selectTask(page, 'T_bill');
  await expect(sessionsBody(page)).toBeVisible();
  await expect(side(page)).toHaveCount(0);
  expect(adeWrites(control)).toHaveLength(0);
});

test('toggling the side keeps the terminal, claimed once', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, reattached);
  await openSessions(page, 'T_bill');
  await expect(page.locator(part('terminal-rows'))).toContainText('held-input');
  await toggle(page).click();
  await expect(side(page)).toHaveCount(0);
  await expect(page.locator(part('terminal-rows'))).toContainText('held-input');
  await toggle(page).click();
  await expect(side(page)).toBeVisible();
  expect(calls(control, IPC.terminalClaim)).toHaveLength(1);
});

test('a board branch row opens a hidden side on Details', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [layoutWith({ sideOpen: false })]);
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="b_cart"]`)
    .first()
    .click();
  await expect(page.locator(t('ade-main-tab'))).toBeVisible();
  await expect(page.locator(`${t('ade-task-branch')}[data-branch-id="b_cart"]`)).toBeVisible();
});

test('a task with only stopped sessions lists them and leaves the keyboard', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [stoppedOnly()]);
  await openSessions(page, 'T_bill');
  await expect(page.locator(t('ade-sessions-list'))).toBeVisible();
  await expect(page.locator(t('ade-sessions-row'))).toHaveCount(6);
  await expect(page.locator(t('repo-terminal-host'))).toHaveCount(0);
  await expect(page.locator(t('ade-sessions-menu-trigger'))).toBeVisible();
  await settle(page, 'the list must not take the keyboard', 400);
  await expect(page.locator(t('ade-sessions-menu-filter'))).not.toBeFocused();
});

test('the list shows every session of a task picked after one with fewer', async ({ relaunch }) => {
  const fx = adeFixture<{ sessions: { taskId: string }[] }>('sessions');
  const bill = fx.sessions.filter((s) => s.taskId === 'T_bill');
  const one = { ...bill[0], id: 'only', taskId: 'T_cart' };
  const { window: page } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSessions,
      response: { sessions: [one, ...bill].map((s) => ({ ...s, state: 'stopped' })) },
    },
  ]);
  await openSessions(page, 'T_cart');
  await expect(page.locator(t('ade-sessions-row'))).toHaveCount(1);
  await openSessions(page, 'T_bill');
  await expect(page.locator(t('ade-sessions-row'))).toHaveCount(bill.length);
});

test('a task with no session offers Start', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
  ]);
  await openSessions(page, 'T_cart');
  await expect(page.locator(t('ade-sessions-empty'))).toContainText('No sessions yet');
  const start = page.locator(t('ade-sessions-empty-start'));
  await expect(start).toBeEnabled();
  await start.click();
  await expect(
    page.locator('[data-testid^="menu-item-ade-task-launch-agent-"]').first(),
  ).toBeVisible();
});

test('a task without a worktree disables Start and says why', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    adeBoardSnapshot((b) => {
      b.branches = b.branches.filter((x) => x.taskId !== 'T_alerts');
    }),
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
  ]);
  await openSessions(page, 'T_alerts');
  await expect(page.locator(t('ade-sessions-empty'))).toContainText('No worktree yet');
  await expect(page.locator(t('ade-sessions-empty-start'))).toBeDisabled();
});

// What says a state on Details: none of it may run past the side.
const STATE_MARKS = [
  'ade-tag',
  'ade-branch-repo',
  'ade-branch-name',
  'ade-base-marker',
  'ade-branch-pushed',
  'ade-branch-merged',
  'ade-landed-more',
  'ade-task-branch-menu',
  'ade-task-branch-pr',
  'ade-task-branch-pr-base',
  'ade-parent-chip',
  'ade-card-child',
  'ade-step-rail-item',
  'ade-needs-you',
  'ade-links-row-primary',
  'ade-links-row-host',
  'ade-links-row-state',
];

for (const width of [300, 320, 480]) {
  test(`at ${width} wide every state on Details stays inside the side`, async ({ relaunch }) => {
    const { window: page } = await openPlan(relaunch, [sideAt(width), ...crowdedDetails()]);
    await selectTask(page, 'T_bill');
    await expect(side(page)).toBeVisible();
    await expect(side(page).locator(t('ade-step-rail-item')).first()).toBeVisible();
    const frame = await box(side(page));
    expect(Math.round(frame.width)).toBe(width);
    const out: string[] = [];
    for (const id of STATE_MARKS) {
      const found = await side(page).locator(t(id)).all();
      if (found.length === 0) out.push(`${id} missing`);
      for (const mark of found) {
        const at = await box(mark);
        if (at.x < frame.x - 1 || at.x + at.width > frame.x + frame.width + 1)
          out.push(`${id} ${Math.round(at.x - frame.x)}+${Math.round(at.width)}`);
      }
    }
    // Deployed chips give way to the count at narrow widths; any drawn one lies inside.
    const deployed = await side(page).locator(t('ade-branch-deployed')).all();
    if (width === 480) expect(deployed.length).toBeGreaterThan(0);
    for (const mark of deployed) {
      const at = await box(mark);
      if (at.x < frame.x - 1 || at.x + at.width > frame.x + frame.width + 1)
        out.push(`ade-branch-deployed ${Math.round(at.x - frame.x)}+${Math.round(at.width)}`);
    }
    expect(out).toEqual([]);
  });
}

const middle = (at: { y: number; height: number }) => at.y + at.height / 2;

test('at 1024 with the side open the task keeps one header line and whole rows', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, crowdedDetails());
  await page.setViewportSize({ width: 1024, height: 768 });
  await selectTask(page, 'T_bill');
  await expect(side(page)).toBeVisible();
  const control = Number.parseFloat(token('--kira-h-sm'));

  const [list, sessions, aside, head, title, actions] = await Promise.all(
    [
      page.locator(t('ade-plan')),
      sessionsBody(page),
      side(page),
      page.locator(t('ade-panel-head')),
      page.locator(t('ade-panel-title')),
      page.locator(t('ade-panel-actions')),
    ].map(box),
  );
  expect(list.width).toBeGreaterThanOrEqual(360);
  expect(sessions.width).toBeGreaterThanOrEqual(340);
  expect(Math.round(aside.width)).toBe(300);
  expect(Math.abs(middle(title) - middle(actions))).toBeLessThanOrEqual(2);
  expect(head.height).toBeLessThanOrEqual(2.5 * control);
  expect(title.width).toBeGreaterThanOrEqual(160);

  const strip = await box(page.locator(t('ade-session-strip')));
  const tabs = await page
    .locator(`${t('ade-session-strip')} [data-testid^="ade-session-tab-"]`)
    .all();
  let whole = 0;
  for (const tab of tabs) {
    const at = await box(tab);
    if (at.x >= strip.x - 1 && at.x + at.width <= strip.x + strip.width + 1) whole++;
  }
  expect(whole).toBeGreaterThanOrEqual(2);

  for (const link of await side(page).locator(t('ade-links-row')).all())
    expect((await box(link)).height).toBeLessThanOrEqual(control);

  const sameLine = async (ids: string[]) => {
    const found = await Promise.all(ids.map((id) => box(side(page).locator(t(id)))));
    const ys = found.map(middle);
    expect(Math.max(...ys) - Math.min(...ys), ids.join()).toBeLessThanOrEqual(2);
  };
  await sameLine(['ade-estimate-num', 'ade-estimate-unit', 'ade-estimate-clear']);
  await sameLine(['ade-add-repo', 'ade-add-branch']);

  // Two days long, so the card words its schedule.
  const meta = page.locator(`${t('ade-card')}[data-task-id="T_bill"] ${t('ade-card-meta')}`);
  const { width, clientWidth } = await scroll(meta).read();
  expect(width).toBeLessThanOrEqual(clientWidth + 1);
});
