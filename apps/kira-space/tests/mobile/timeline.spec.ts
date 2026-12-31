import type { Page } from '@playwright/test';
import { parseStepsText, renderedSteps } from '../support/stepsText';
import { ACTIVITY, ACTIVITY_LABEL, expectStackedInOrder, MAIN } from '../support/taskLayout';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { openTaskByRoute } from './support/taskRoute';

// Contract ade-timeline; backend half: flows/adeflow TestTaskTimeline. The phone shows the same
// rail as the desktop, vertical, on top; the events follow the notes and share the Activity
// Timeline toggle state.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

// The open state persists per device, so click only when closed.
async function openTimeline(page: Page): Promise<void> {
  const toggle = page.locator(t('task-timeline-toggle'));
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
}

test.beforeEach(async ({ server, app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = contract('mobile-task', 'http:GET /api/ade/board#task-detail');
  server.state.replies.timeline = contract('ade-timeline', 'TaskTimeline');
  await app();
});

test('contract: the task screen shows Main sections, then Activity with notes before events', async ({
  page,
  server,
}) => {
  await openTaskByRoute(page, server.url, FIX);
  const { lines } = parseStepsText(
    contract<{ stepsText: string }>('ade-timeline', 'TaskTimeline').stepsText,
  );
  const items = page.locator(`${t('ade-task-steps')} ${t('ade-step-rail-item')}`);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  const rail = await page.locator(t('ade-task-steps')).boundingBox();
  const head = await page.locator(t('task-head')).boundingBox();
  expect(rail && head && rail.y > head.y).toBe(true);
  await expect(page.locator(t('task-activity-title'))).toHaveText(ACTIVITY_LABEL);
  const activity = await page.locator(t('task-activity')).boundingBox();
  for (const id of MAIN.phone) {
    const box = page.locator(t(id));
    if ((await box.count()) === 0) continue;
    const main = await box.boundingBox();
    expect(main && activity && main.y < activity.y).toBe(true);
  }
  await expectStackedInOrder(
    ACTIVITY.phone.map((id) => page.locator(`${t('task-activity')} ${t(id)}`)),
    (box) => expect(box).toBeVisible(),
  );
});

test('contract: the task screen nests substeps and shows the total', async ({ page, server }) => {
  const sub = contract<{ stepsText: string }>('ade-timeline', 'Substeps#timeline');
  server.state.replies.timeline = sub;
  await openTaskByRoute(page, server.url, FIX);
  const { lines, total } = parseStepsText(sub.stepsText);
  const items = page.locator(`${t('ade-task-steps')} ${t('ade-step-rail-item')}`);
  await expect(items).toHaveCount(lines.length);
  expect(await renderedSteps(items)).toEqual(lines);
  await expect(page.locator(t('ade-step-rail-total'))).toHaveText(`Substeps ${total}`);
  const tile = page.locator(`${t('ade-step-rail-item')}[data-depth="1"]`).first();
  const owner = page
    .locator(`${t('ade-step-rail-item')}[data-depth="0"]`)
    .filter({ has: page.locator(t('ade-step-rail-sub')) })
    .first()
    .locator(t('ade-step-rail-name'))
    .first();
  const subBox = await tile.boundingBox();
  const nameBox = await owner.boundingBox();
  expect(subBox && nameBox && subBox.y > nameBox.y).toBe(true);
});

test('contract: an off route event shows its badge text and no reason', async ({
  page,
  server,
}) => {
  await openTaskByRoute(page, server.url, FIX);
  await openTimeline(page);
  const off = page.locator(`${t('task-timeline-event')}[data-off-route="true"]`);
  await expect(off).toHaveCount(1);
  await expect(off).toContainText('Off route');
  await expect(off).toContainText('No reason given');
});

test('the timeline is closed until opened, the rail stays visible', async ({ page, server }) => {
  await openTaskByRoute(page, server.url, FIX);
  const toggle = page.locator(t('task-timeline-toggle'));
  const count = contract<{ events: unknown[] }>('ade-timeline', 'TaskTimeline').events.length;
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator(t('task-timeline-event'))).toHaveCount(0);
  await expect(toggle).toContainText(String(count));
  await expect(page.locator(t('ade-step-rail'))).toBeVisible();
  await toggle.click();
  await expect(page.locator(t('task-timeline-event'))).toHaveCount(count);
  await expect(page.locator(t('ade-step-rail'))).toBeVisible();
});

test('contract: badges and decision lines on the phone', async ({ page, server }) => {
  const div = contract<{ events: { kind: string }[] }>('ade-timeline', 'Divergence#timeline');
  server.state.replies.timeline = div;
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${t('ade-step-rail-item')}[data-off-playbook="true"]`)).toHaveCount(2);
  await expect(page.locator(t('ade-step-rail-off-playbook')).first()).toHaveText('Off playbook');
  // The phone shows the reason as a muted line, not a tooltip badge.
  await expect(page.locator(t('ade-step-rail-divergence'))).toBeHidden();
  const line = page.locator(t('ade-step-rail-divergence-line'));
  await expect(line).toContainText('Divergence accepted');
  await expect(line).toContainText('the user asked for it');
  await openTimeline(page);
  const events = page.locator(t('task-timeline-event'));
  await expect(events).toHaveCount(div.events.length);
  await expect(events.filter({ hasText: 'Extra accepted as a divergence' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Ship sent back' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Ship accepted' })).toHaveCount(1);
  await expect(events.filter({ hasText: 'Finish forwarded to orchestrator' })).toHaveCount(1);
});

test('contract: a message shows how far it got and its sender task on the phone', async ({
  page,
  server,
}) => {
  const states = ['queued', 'held', 'sent', 'unconfirmed', 'delivered'];
  const tl = contract<{ events: { kind: string; at: number }[] }>('ade-timeline', 'TaskTimeline');
  const msg = tl.events.find((e) => e.kind === 'message');
  server.state.replies.timeline = {
    ...tl,
    events: states.map((mailState, i) => ({
      ...msg,
      id: `m_${i}`,
      taskId: 'T',
      at: Date.now() - i * 60_000,
      mailState,
      fromTitle: mailState === 'delivered' ? 'Alerts API' : undefined,
    })),
  };
  await openTaskByRoute(page, server.url, FIX);
  await openTimeline(page);
  const chips = page.locator(t('ade-timeline-delivery'));
  await expect(chips).toHaveCount(states.length);
  expect(new Set(await chips.allTextContents())).toEqual(
    new Set(['Queued', 'Waiting on unsent text', 'Sent', 'Not confirmed', 'Delivered']),
  );
  await expect(
    page.locator(t('task-timeline-event')).filter({ hasText: 'From task Alerts API' }),
  ).toHaveCount(1);
});

type LineEvent = { id: string; kind: string; step?: string; path?: string };
const EVENT_LINES = [
  {
    what: 'a stop reminder',
    name: 'ade-stop-reminder',
    ref: 'Event#reminder',
    line: (e: LineEvent) => `Stopped with ${e.step} unfinished`,
  },
];
for (const c of EVENT_LINES) {
  test(`contract: ${c.what} shows its line on the phone`, async ({ page, server }) => {
    const event = contract<LineEvent>(c.name, c.ref);
    server.state.replies.timeline = {
      ...contract<object>('ade-timeline', 'TaskTimeline'),
      events: [{ ...event, taskId: 'T', at: Date.now() }],
    };
    await openTaskByRoute(page, server.url, FIX);
    await openTimeline(page);
    await expect(page.locator(t('task-timeline-event'))).toContainText(c.line(event));
  });
}

// Contract ade-kira-timeline; backend half: flows/adeflow TestKiraTimeline.
test('contract: Kira events and the last tool show on the phone', async ({ page, server }) => {
  const kira = contract<{ events: { kind: string; status?: string; ended?: string }[] }>(
    'ade-kira-timeline',
    'KiraTimeline#timeline',
  );
  const now = Date.now();
  server.state.replies.timeline = {
    ...contract<object>('ade-timeline', 'TaskTimeline'),
    events: kira.events.map((e, i) => ({
      ...e,
      id: `k_${i}`,
      taskId: 'T',
      at: now - (kira.events.length - i) * 60_000,
    })),
  };
  await openTaskByRoute(page, server.url, FIX);
  await openTimeline(page);
  const events = page.locator(t('task-timeline-event'));
  await expect(events).toHaveCount(kira.events.length);
  expect(await events.evaluateAll((els) => els.map((el) => el.getAttribute('data-kind')))).toEqual(
    kira.events.map((e) => e.kind).reverse(),
  );
  await expect(events.first()).toContainText('Orchestrator closed');
  const failed = page.locator(`${t('task-timeline-event')}[data-status="failed"]`);
  await expect(failed).toHaveCount(2);
  for (const i of [0, 1]) await expect(failed.nth(i)).toContainText('CI failed on');
  await expect(events.filter({ hasText: 'PR #7 merged' })).toHaveCount(1);
  for (const line of ['Changes requested on PR #7', 'PR #7 approved', 'PR #7 closed without merge'])
    await expect(events.filter({ hasText: line })).toHaveCount(1);
});

test('contract: a session line shows its last tool on the phone', async ({ page, server }) => {
  const kira = contract<{ sessions: Record<string, unknown>[] }>(
    'ade-kira-timeline',
    'KiraTimeline#sessions',
  );
  const mobile = contract<{ sessions: Record<string, unknown>[] }>(
    'mobile-task',
    'http:GET /api/ade/sessions#task-detail',
  );
  const [first, ...rest] = mobile.sessions;
  server.state.replies.sessions = {
    sessions: [{ ...first, lastTool: kira.sessions[0]?.lastTool }, ...rest],
  };
  server.state.replies.log = contract('mobile-task', 'http:GET /api/ade/log#task-detail');
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('plan-session-last-tool'))).toHaveText('Last tool Bash');
});

// Contract ade-repo-wake; backend half: flows/adeflow TestRepoWake.
test('contract: each notice Kira sends an agent has its own line on the phone', async ({
  page,
  server,
}) => {
  const wake = contract<{ events: object[] }>('ade-repo-wake', 'RepoWake#timeline');
  server.state.replies.timeline = {
    ...contract<object>('ade-timeline', 'TaskTimeline'),
    events: wake.events.map((e, i) => ({ ...e, id: `w_${i}`, taskId: 'T', at: i + 1 })),
  };
  await openTaskByRoute(page, server.url, FIX);
  await openTimeline(page);
  const events = page.locator(t('task-timeline-event'));
  for (const line of [
    'CI failed on feat/api-sup',
    'feat/api-sup has changes requested',
    'feat/api-sup is approved',
    'feat/api-sup conflicts with its base',
  ])
    await expect(events.filter({ hasText: `Kira told the agent: ${line}` }).first()).toBeVisible();
});
