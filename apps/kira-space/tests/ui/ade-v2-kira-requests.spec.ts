import { expect, test, type UiPage } from './fixtures';
import {
  adeBoard,
  alertsApiBoard,
  openActivity,
  openPlan,
  openTask,
  showDetailsTimeline,
} from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Contract ade-kira-requests; backend half: flows/adeflow kirarequest_test.go, supervise_test.go
// and spawn_test.go (TestAgentSpawnDeclaresRepo). Kira requests are messages to the orchestrator;
// supervision and spawn show on the same timeline.

const TASK = 'T_alerts';

interface Orchestrator {
  state: string;
}

interface TimelineFx {
  events: { id: string; taskId: string; kind?: string; request?: string; mailState?: string }[];
}

function timeline(key: string, edit: (tl: TimelineFx) => void = () => {}): ControlSnapshot {
  const fx = structuredClone(contract<TimelineFx>('ade-kira-requests', key));
  fx.events = fx.events.map((e, i) => ({ ...e, id: `req_${i}`, taskId: TASK }));
  edit(fx);
  return { response: fx, channel: IPC.adeTaskTimeline };
}

const entries = (page: UiPage, kind: string) =>
  page.locator(`${t('ade-details-timeline-entry')}[data-event="${kind}"]`);

async function openOrchestrator(
  relaunch: Parameters<typeof openPlan>[0],
  orchestrator: Orchestrator,
): Promise<UiPage> {
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === TASK) as unknown as Record<string, unknown>;
    task.orchestrator = orchestrator;
  });
  const { window } = await openPlan(relaunch, [{ channel: IPC.adeTaskBoard, response: board }]);
  return window;
}

const cardOf = (page: UiPage) => page.locator(`${t('ade-card')}[data-task-id="${TASK}"]`);

test('contract: a given-up orchestrator raises no chip and offers Start', async ({ relaunch }) => {
  const gaveUp = contract<{ orchestrator: Orchestrator }>('ade-kira-requests', 'Board#gaveUp');
  const page = await openOrchestrator(relaunch, gaveUp.orchestrator);
  await expect(cardOf(page).locator(t('ade-task-status'))).toHaveCount(0);
  await openTask(page, TASK);
  await expect(page.locator(`${t('ade-panel')} ${t('ade-task-status')}`)).toHaveCount(0);
  await expect(page.locator(`${t('ade-panel')} ${t('ade-orchestrator-start')}`)).toBeVisible();
});

test('contract: a request is a message to the orchestrator, queued until it takes it', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    timeline('Timeline#requests', (tl) => {
      for (const e of tl.events) if (e.request) e.mailState = 'queued';
    }),
  ]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const requests = entries(page, 'message').filter({
    hasText: 'Kira asked the orchestrator to rebase feat/a',
  });
  await expect(requests).toHaveCount(1);
  await expect(requests.locator(t('ade-timeline-delivery'))).toHaveText('Queued');
});

test('contract: each restart of a crashed orchestrator is logged', async ({ relaunch }) => {
  const fx = contract<TimelineFx>('ade-kira-requests', 'Timeline#restarts');
  const { window: page } = await openPlan(relaunch, [timeline('Timeline#restarts')]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  await expect(entries(page, 'restart')).toHaveCount(
    fx.events.filter((e) => e.kind === 'restart').length,
  );
  await expect(entries(page, 'restart').first()).toContainText('exit code 1');
});

test('contract: a spawned agent shows its name, model and effort', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [timeline('Timeline#spawn')]);
  await openActivity(page, TASK);
  await showDetailsTimeline(page);
  const spawn = entries(page, 'spawn');
  await expect(spawn).toHaveCount(1);
  await expect(spawn).toContainText('helper');
  await expect(spawn).toContainText('sonnet');
});

test('contract: a spawn in a new repo shows its row on the board', async ({ relaunch }) => {
  const rows = contract<Parameters<typeof alertsApiBoard>[0]>(
    'ade-kira-requests',
    'AdeTaskService.Board#spawnDeclared',
  );
  const [row] = rows;
  if (!row) throw new Error('contract has no row');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: alertsApiBoard(rows) },
  ]);
  await openTask(page, TASK);
  await expect(page.locator(t('ade-branch-row')).filter({ hasText: String(row.name) })).toHaveCount(
    1,
  );
});
