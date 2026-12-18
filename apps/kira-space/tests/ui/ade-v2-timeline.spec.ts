import { compareNatural } from '@workbench/behaviour/match';
import { parseStepsText, renderedSteps } from '../support/stepsText';
import { expect, test } from './fixtures';
import {
  adeBoard,
  openActivity,
  openPlan,
  openSessions,
  openTask,
  showDetailsTimeline,
} from './support/adeV2';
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
    step?: string;
    decision?: string;
    finishOf?: string;
    text?: string;
  }[];
  steps: { name: string }[];
  playbook?: string;
  playbookFound?: boolean;
  stepsText: string;
  closed?: number;
  total?: number;
  status: string;
  waitingOn: string;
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
  await openActivity(page, TASK);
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
  await openActivity(page, TASK);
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
  await openActivity(page, TASK);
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

test('a board task flagged needsYou shows the review requested chip on its card', async ({
  relaunch,
}) => {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK);
    if (task) Object.assign(task, { needsYou: true });
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await expect(
    page.locator(
      `${t('ade-card')}[data-task-id="${TASK}"] ${t('ade-task-status')}[data-kind="review requested"]`,
    ),
  ).toBeVisible();
});

test('contract: off playbook and divergence badges, decision and forwarded finish lines', async ({
  relaunch,
}) => {
  const div = contract<TimelineFx>('ade-timeline', 'Divergence#timeline');
  const finished = contract<string>('ade-stop-gate', 'Forward#finished');
  const sentBack = contract<string>('ade-stop-gate', 'Message#sentBack');
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => Object.assign(tl, { ...div, events: div.events })),
  ]);
  await openTask(page, TASK);
  const off = page.locator(`${t('ade-step-rail-item')}[data-off-playbook="true"]`);
  await expect(off).toHaveCount(2);
  await expect(off.first().locator(t('ade-step-rail-off-playbook'))).toHaveText('Off playbook');
  const diverged = page.locator(`${t('ade-step-rail-item')}[data-divergence]`);
  await expect(diverged).toHaveCount(1);
  await expect(diverged).toHaveAttribute('data-divergence', 'the user asked for it');
  await expect(diverged.locator(t('ade-step-rail-divergence'))).toHaveText('Divergence accepted');
  await expect(page.locator(t('ade-step-rail-divergence-line'))).toBeHidden();
  // The badge's tooltip carries the reason.
  await diverged.locator(t('ade-step-rail-divergence')).hover();
  await expect(page.getByRole('tooltip').first()).toContainText('the user asked for it');

  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const entry = (kind: string) =>
    page.locator(`${t('ade-details-timeline-entry')}[data-event="${kind}"]`);
  await expect(entry('divergence')).toContainText('Extra accepted as a divergence');
  await expect(entry('step.goto').filter({ hasText: 'sent back' })).toContainText('Ship sent back');
  await expect(entry('step.finish').filter({ hasText: 'accepted' })).toContainText('Ship accepted');
  const forwarded = entry('message').filter({ hasText: 'Finish forwarded' });
  await expect(forwarded).toContainText('Finish forwarded to orchestrator');
  await expect(forwarded).toContainText(finished.split('\n')[1] ?? '');
  await expect(entry('message').filter({ hasText: 'back with you' })).toContainText(sentBack);
});

test('no playbook file means no off playbook badge', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) =>
      Object.assign(tl, { ...fx(), events: tl.events, playbookFound: false }),
    ),
  ]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-step-rail-off-playbook'))).toHaveCount(0);
});

test('contract: a stop reminder shows a timeline line and a stopped chip on the card', async ({
  relaunch,
}) => {
  const event = contract<TimelineFx['events'][number] & { reminder: string }>(
    'ade-stop-reminder',
    'Event#reminder',
  );
  const reminder = contract<{ kind: string; step: string; at: number }>(
    'ade-stop-reminder',
    'Task#reminder',
  );
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK);
    if (task) Object.assign(task, { reminder: { ...reminder, at: Date.now() } });
  });
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.events = [{ ...event, id: 'e_rem', taskId: TASK, at: Date.now() }];
    }),
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await expect(
    page.locator(
      `${t('ade-card')}[data-task-id="${TASK}"] ${t('ade-task-status')}[data-kind="stopped"]`,
    ),
  ).toBeVisible();
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  await expect(
    page.locator(`${t('ade-details-timeline-entry')}[data-event="stop.reminder"]`),
  ).toContainText(`Stopped with ${event.step} unfinished`);
});

test('contract: a sub-task made without approval shows its line and Undo archives it', async ({
  relaunch,
}) => {
  const event = contract<TimelineFx['events'][number] & { title: string }>(
    'ade-task-auto-create',
    'Event#autoCreate',
  );
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.events = [
        { ...event, id: 'e_auto', taskId: TASK, at: Date.now(), childId: TASK } as never,
      ];
    }),
    {
      channel: IPC.adeTaskArchiveRisk,
      response: {
        taskId: TASK,
        branches: [
          { branchId: 'b', worktree: '', dirty: [], unmerged: 0, blocked: '', dirtyToken: '' },
        ],
      },
    },
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const entry = page.locator(`${t('ade-details-timeline-entry')}[data-event="auto.accept"]`);
  await expect(entry).toContainText(`Created sub-task ${event.title} without asking`);
  await entry.locator(t('ade-timeline-undo')).click();
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
});

test('contract: an auto-accepted note edit shows its line and Undo calls undoAccept', async ({
  relaunch,
}) => {
  const event = contract<TimelineFx['events'][number] & { path: string }>(
    'ade-auto-accept-undo',
    'Event#note',
  );
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.events = [{ ...event, id: 'e_note', taskId: TASK, at: Date.now() } as never];
    }),
    { channel: IPC.adeTaskUndoAccept, response: null },
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const entry = page.locator(`${t('ade-details-timeline-entry')}[data-event="auto.accept"]`);
  await expect(entry).toContainText(`Accepted another agent’s change to note ${event.path}`);
  await entry.locator(t('ade-timeline-undo')).click();
  await expect(entry.locator(t('ade-timeline-undo-error'))).toHaveCount(0);
});

test('contract: a review task that became a task shows its kind.change line', async ({
  relaunch,
}) => {
  const event = contract<TimelineFx['events'][number]>('ade-review-task-write', 'Event#kindChange');
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.events = [{ ...event, id: 'e_kind', taskId: TASK, at: Date.now() }];
    }),
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  await expect(
    page.locator(`${t('ade-details-timeline-entry')}[data-event="kind.change"]`),
  ).toContainText('Review task became a task so an agent could write to it');
});

// Contract ade-kira-timeline; backend half: flows/adeflow TestKiraTimeline. Lines in its order.
const KIRA_LINES = [
  'Orchestrator started',
  'Orchestrator needs your input',
  'Orchestrator compacted its context · reminder sent',
  'Orchestrator finished · last tool Bash',
  'PR #7 opened on feat/KIRA-12-login',
  'CI failed on feat/KIRA-12-login',
  'CI passed on feat/KIRA-12-login',
  'PR #7 merged',
  'Orchestrator closed',
];

test('contract: Kira events show their lines, icons and the failed CI status', async ({
  relaunch,
}) => {
  const kira = contract<{ events: TimelineFx['events'] }>(
    'ade-kira-timeline',
    'KiraTimeline#timeline',
  );
  const now = Date.now();
  const { window: page } = await openPlan(relaunch, [
    timelineSnapshot((tl) => {
      tl.events = kira.events.map((e, i) => ({
        ...e,
        id: `k_${i}`,
        taskId: TASK,
        at: now - (kira.events.length - i) * 60_000,
      }));
    }),
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const records = page.locator(
    `${t('ade-details-timeline-entry')}:not([data-event="created"]):not([data-event="branch"]):not([data-event="artifact"])`,
  );
  await expect(records).toHaveCount(KIRA_LINES.length);
  const newestFirst = [...KIRA_LINES].reverse();
  for (const [i, line] of newestFirst.entries()) await expect(records.nth(i)).toContainText(line);
  await expect(
    page.locator(`${t('ade-details-timeline-entry')}[data-status="failed"]`),
  ).toHaveCount(1);
  await expect(
    page.locator(`${t('ade-details-timeline-entry')}[data-status="failed"]`),
  ).toContainText('CI failed on');
});

test('contract: a session row shows its last tool', async ({ relaunch }) => {
  const kira = contract<{ sessions: Record<string, unknown>[] }>(
    'ade-kira-timeline',
    'KiraTimeline#sessions',
  );
  const sessions = kira.sessions.map((s) => ({ ...s, taskId: 'T_bill', state: 'running' }));
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: { sessions } },
  ]);
  await openSessions(page, 'T_bill');
  await page.locator(t('ade-sessions-menu-trigger')).click();
  await expect(page.locator(t('ade-session-last-tool'))).toHaveText('Last tool Bash');
});
