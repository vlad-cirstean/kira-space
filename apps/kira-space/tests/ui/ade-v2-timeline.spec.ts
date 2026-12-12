import { compareNatural } from '@workbench/behaviour/match';
import { parseStepsText, renderedSteps } from '../support/stepsText';
import { expect, test } from './fixtures';
import { adeBoard, openDetails, openPlan, openTask, showDetailsTimeline } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Contract ade-timeline; backend half: flows/adeflow TestTaskTimeline (timeline_test.go). The rail
// is the Main tab's top; the events join the Details list behind its Timeline toggle.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_alerts';

interface TimelineFx {
  events: {
    id: string;
    taskId: string;
    kind: string;
    at: number;
    offRoute?: boolean;
    deliveredAt?: number;
  }[];
  steps: { name: string }[];
  stepsText: string;
  closed?: number;
  total?: number;
  statusId: string;
  needsYou: boolean;
}

const fx = () => contract<TimelineFx>('ade-timeline', 'TaskTimeline');

function timelineSnapshot(edit: (tl: TimelineFx) => void = () => {}): ControlSnapshot {
  const tl = structuredClone(fx());
  tl.events = tl.events.map((e, i) => ({ ...e, id: `e_${i}`, taskId: TASK }));
  edit(tl);
  return { channel: IPC.adeTaskTimeline, response: tl };
}

test('contract: the rail shows the canonical step text, item by item', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [timelineSnapshot()]);
  await openTask(page, TASK);
  const items = page.locator(t('ade-step-rail-item'));
  const { lines } = parseStepsText(fx().stepsText);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  await expect(page.locator(t('ade-step-rail-total'))).toHaveCount(0);
  // The route marker names the step to return to.
  const failing = page.locator(`${t('ade-step-rail-item')}:not([data-on-fail=""])`).first();
  await expect(failing.locator(t('ade-step-rail-on-fail')).first()).toContainText(
    (await failing.getAttribute('data-on-fail')) ?? '',
  );
});

test('contract: substeps render nested, with progress, reasons and the total', async ({
  relaunch,
}) => {
  const sub = contract<TimelineFx>('ade-timeline', 'Substeps#timeline');
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => Object.assign(tl, { ...sub, events: tl.events })),
  ]);
  await openTask(page, TASK);
  const items = page.locator(t('ade-step-rail-item'));
  const { lines, total } = parseStepsText(sub.stepsText);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  await expect(page.locator(t('ade-step-rail-total'))).toHaveText(`Substeps ${total}`);
  // The state name is screen-reader text; progress sits beside the name of a step with substeps.
  await expect(page.locator(`[data-mark="[~]"] ${t('ade-step-rail-state')}`).first()).toHaveText(
    'Partly done',
  );
  const parents = page.locator(`${t('ade-step-rail-item')}:not([data-progress=""])`);
  expect(await parents.count()).toBeGreaterThan(0);
  for (const li of await parents.all()) {
    await expect(li.locator(t('ade-step-rail-progress')).first()).toHaveText(
      (await li.getAttribute('data-progress')) ?? '',
    );
  }
  const subs = page.locator(`${t('ade-step-rail-sub')} ${t('ade-step-rail-item')}`);
  await expect(subs.locator(t('ade-step-rail-progress'))).toHaveCount(0);
});

test('task events join the Details list behind the Timeline toggle', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [timelineSnapshot()]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-details-timeline-entry'))).toHaveCount(0);
  await expect(page.locator(t('ade-timeline-off-route'))).toHaveCount(0);
  await openDetails(page, TASK);
  const records = page.locator(
    `${t('ade-details-timeline-entry')}:not([data-event="created"]):not([data-event="branch"]):not([data-event="artifact"])`,
  );
  await expect(records).toHaveCount(0);
  await showDetailsTimeline(page);
  const kinds = fx()
    .events.map((e, i) => ({ id: `e_${i}`, kind: e.kind, at: e.at }))
    .sort((a, b) => b.at - a.at || compareNatural(`record:${a.id}`, `record:${b.id}`))
    .map((e) => e.kind);
  await expect(records).toHaveCount(kinds.length);
  expect(
    await records.evaluateAll((els) => els.map((el) => el.getAttribute('data-event'))),
  ).toEqual(kinds);
  await expect(page.locator(t('ade-step-rail'))).toHaveCount(0);
});

test('the rail sits above the fields on the Main tab', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [timelineSnapshot()]);
  await openTask(page, TASK);
  const rail = await page.locator(t('ade-task-steps')).boundingBox();
  const fields = await page.locator(t('ade-main-fields')).boundingBox();
  expect(rail && fields && rail.y < fields.y).toBe(true);
});

test('the current step is marked and a repeat shows its count', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.stepsText = '[x] 1 plan\n[>] 2 build  x2';
      tl.steps = [{ name: 'plan' }, { name: 'build' }];
      Object.assign(tl.steps[0] as object, { mark: 'done', repeats: 1 });
      Object.assign(tl.steps[1] as object, { mark: 'current', repeats: 2 });
    }),
  ]);
  await openTask(page, TASK);
  await expect(page.locator(`${t('ade-step-rail-item')}[aria-current="step"]`)).toContainText(
    'build',
  );
  await expect(page.locator(t('ade-step-rail-item')).nth(1)).toContainText('Run 2 times');
});

test('contract: an enter off the declared route shows an off route badge and no reason', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [timelineSnapshot()]);
  await openDetails(page, TASK);
  await showDetailsTimeline(page);
  const off = page.locator(`${t('ade-details-timeline-entry')}[data-off-route="true"]`);
  await expect(off).toHaveCount(1);
  await expect(off.locator(t('ade-timeline-off-route'))).toBeVisible();
  await expect(off).toContainText('No reason given');
});

test('contract: queued and delivered messages are told apart', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      const msgs = tl.events.filter((e) => e.kind === 'message');
      msgs.forEach((m, i) => {
        m.deliveredAt = i === 0 ? 0 : 1_790_000_000_000;
      });
    }),
  ]);
  await openDetails(page, TASK);
  await showDetailsTimeline(page);
  const rows = page.locator(`${t('ade-details-timeline-entry')}[data-event="message"]`);
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0).locator(t('ade-timeline-delivery'))).toBeVisible();
  const texts = await rows.locator(t('ade-timeline-delivery')).allTextContents();
  expect(new Set(texts)).toEqual(new Set(['Queued', 'Delivered']));
});

test('needs you shows a badge on the Main tab', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.needsYou = true;
    }),
  ]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-needs-you'))).toBeVisible();
});

test('a board task flagged needsYou shows the badge on its card', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK);
    if (task) Object.assign(task, { needsYou: true });
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await expect(
    page.locator(`${t('ade-card')}[data-task-id="${TASK}"] ${t('ade-card-needs-you')}`),
  ).toBeVisible();
});
