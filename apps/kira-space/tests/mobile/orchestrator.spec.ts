import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { boardWith, idOf, openTaskByRoute } from './support/taskRoute';

// The phone offers Start for an orchestrator that is off and lists what was asked of the user; it
// never rebases or opens a diff. Backend half: flows/adeflow TestKiraRequest*.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

const board = (state: string) => boardWith(FIX, state);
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

test('an off orchestrator shows the Start hint when agent input is off', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = board('off');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(t('task-orchestrator-start'))).toHaveCount(0);
  await expect(page.locator(t('permission-hint'))).toContainText('Starting agents is off');
});

test('Kira give-up and review asks list under Asked of you, review opens on the computer', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = board('off');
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
  server.state.replies.board = board('live');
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
