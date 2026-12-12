import { expect, test } from './fixtures';
import { adeBoard, openDetails, openPlan, openTask, showDetailsTimeline } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Contract ade-kira-requests; backend half: flows/adeflow kirarequest_test.go, supervise_test.go
// and spawn_test.go. Kira requests are messages to the orchestrator; supervision and spawn show on
// the same timeline.

const t = (id: string) => `[data-testid="${id}"]`;
const TASK = 'T_alerts';

interface Orchestrator {
  state: string;
  waiting: number;
  restarts: number;
}

interface TimelineFx {
  events: {
    id: string;
    taskId: string;
    kind: string;
    at: number;
    deliveredAt?: number;
    request?: string;
    attempt?: number;
    to?: string;
    text?: string;
  }[];
  steps: { name: string }[];
  stepsText: string;
  statusId: string;
  needsYou: boolean;
}

function timeline(key: string, edit: (tl: TimelineFx) => void = () => {}): ControlSnapshot {
  const tl = structuredClone(contract<TimelineFx>('ade-kira-requests', key));
  tl.events = tl.events.map((e, i) => ({ ...e, id: `e_${i}`, taskId: TASK }));
  edit(tl);
  return { channel: IPC.adeTaskTimeline, response: tl };
}

const entries = (page: import('@playwright/test').Page, kind: string) =>
  page.locator(`${t('ade-details-timeline-entry')}[data-event="${kind}"]`);

test('contract: a request waits for an orchestrator that is not listening', async ({
  relaunch,
}) => {
  const orchestrator = contract<Orchestrator>('ade-kira-requests', 'Board#waiting');
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK) as unknown as { orchestrator: Orchestrator };
    task.orchestrator = orchestrator;
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-orchestrator-state')).first()).toHaveText(
    'Waiting for the orchestrator',
  );
});

test('contract: a request is a message to the orchestrator, queued until it takes it', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    timeline('Timeline#requests', (tl) => {
      for (const e of tl.events) if (e.request) e.deliveredAt = 0;
    }),
  ]);
  await openDetails(page, TASK);
  await showDetailsTimeline(page);
  const requests = entries(page, 'message').filter({
    hasText: 'Kira asked the orchestrator to rebase feat/a',
  });
  await expect(requests).toHaveCount(1);
  await expect(requests.locator(t('ade-timeline-delivery'))).toHaveText('Queued');
});

test('contract: each restart of a crashed orchestrator is logged, then the task needs you', async ({
  relaunch,
}) => {
  const fx = contract<TimelineFx>('ade-kira-requests', 'Timeline#restarts');
  const { window: page } = await openPlan(relaunch, [timeline('Timeline#restarts')]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-needs-you'))).toBeVisible();
  await openDetails(page, TASK);
  await showDetailsTimeline(page);
  await expect(entries(page, 'restart')).toHaveCount(
    fx.events.filter((e) => e.kind === 'restart').length,
  );
  await expect(entries(page, 'restart').first()).toContainText('exit code 1');
});

test('contract: a spawned agent shows its name, model and effort', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [timeline('Timeline#spawn')]);
  await openDetails(page, TASK);
  await showDetailsTimeline(page);
  const spawn = entries(page, 'spawn');
  await expect(spawn).toHaveCount(1);
  await expect(spawn).toContainText('helper');
  await expect(spawn).toContainText('sonnet');
});
