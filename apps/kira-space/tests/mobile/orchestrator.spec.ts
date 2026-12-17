import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { boardWith, idOf, openTaskByRoute } from './support/taskRoute';

// The phone shows where a Kira request stands and what waits for the user; it never rebases or
// opens a diff. Backend half: flows/adeflow TestKiraRequest*.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

const board = (state: string, waiting: number) => boardWith(FIX, state, waiting);
type Timeline = { events: Record<string, unknown>[] };

const message = (id: string, text: string, extra: Record<string, unknown> = {}) => ({
  id,
  taskId: idOf(FIX),
  at: 1_790_000_000_000 + Number(id.replace(/\D/g, '')),
  kind: 'message',
  actor: { role: 'kira', sessionId: '', name: '' },
  to: 'user',
  text,
  deliveredAt: 1,
  ...extra,
});

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
});

test('a queued Kira request is the task status chip', async ({ page, server, app }) => {
  server.state.replies.board = board('off', 1);
  await app();
  await openTaskByRoute(page, server.url, FIX);
  const chip = page.locator(t('ade-task-status'));
  await expect(chip).toHaveAttribute('data-kind', 'request queued');
  await expect(chip).toHaveText('Request queued');
});

test('an off orchestrator shows the Start hint when agent input is off', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = board('off', 0);
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('task-orchestrator-start'))).toHaveCount(0);
  await expect(page.locator(t('permission-hint'))).toContainText('Starting agents is off');
});

test('a given-up orchestrator shows one review requested chip', async ({ page, server, app }) => {
  const gaveUp = contract<{ needsYou: boolean; orchestrator: { state: string } }>(
    'ade-kira-requests',
    'Board#gaveUp',
  );
  const b = board(gaveUp.orchestrator.state, 0);
  Object.assign(b.tasks.find((x) => x.id === idOf(FIX)) ?? {}, { needsYou: gaveUp.needsYou });
  server.state.replies.board = b;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('ade-task-status'))).toHaveCount(1);
  await expect(page.locator(t('ade-task-status'))).toHaveAttribute('data-kind', 'review requested');
});

test('a standing stop reminder is the task status chip', async ({ page, server, app }) => {
  const reminder = contract<{ kind: string; step: string; at: number }>(
    'ade-stop-reminder',
    'Task#reminder',
  );
  const b = board('live', 0);
  Object.assign(b.tasks.find((x) => x.id === idOf(FIX)) ?? {}, {
    reminder: { ...reminder, at: Date.now() },
  });
  server.state.replies.board = b;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('ade-task-status'))).toHaveAttribute('data-kind', 'stopped');
});

test('Kira give-up and review asks list under Asked of you, review opens on the computer', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = board('off', 0);
  const base = structuredClone(contract<Timeline>('ade-timeline', 'TaskTimeline'));
  base.events = [
    {
      ...message('m1', 'Please review feat/login.', { branchId: 'b_login', branch: 'feat/login' }),
      actor: { role: 'orchestrator', sessionId: '', name: '' },
    },
    message('m2', 'The orchestrator stopped and Kira could not restart it (exit code 1).'),
  ];
  server.state.replies.timeline = base;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  const asks = page.locator(t('task-ask'));
  await expect(asks).toHaveCount(2);
  await expect(asks.nth(1)).toContainText('could not restart');
  await expect(asks.first().locator(t('task-ask-open'))).toHaveText(
    'Open feat/login on your computer to review it.',
  );
  await expect(page.locator('button', { hasText: /approve/i })).toHaveCount(0);
});

test('a reply from the orchestrator or user clears the asks', async ({ page, server, app }) => {
  server.state.replies.board = board('live', 0);
  const tl = structuredClone(contract<Timeline>('ade-timeline', 'TaskTimeline'));
  tl.events = [
    message('m1', 'Review feat/login.'),
    {
      ...message('m2', 'On it.'),
      to: 'orchestrator',
      actor: { role: 'user', sessionId: '', name: '' },
    },
  ];
  server.state.replies.timeline = tl;
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('task-ask'))).toHaveCount(0);
});
