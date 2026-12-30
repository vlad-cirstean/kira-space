import type { ApprovalItem } from '@shared/domain/approvals';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import type { MobileServer } from './support/mockServer';
import { idOf } from './support/taskRoute';

// Frontend half of adeflow TestStatusGlanceEndedDirty: the same ended-and-dirty branch, read on
// the phone. A held request lights the sessions indicator; flows/dbmcpflow
// e2e_approvals_sessions_test.go is its backend half.

const SCENARIO = 'ade-status-glance';
const t = (id: string) => `[data-testid="${id}"]`;
const TERMINAL = 'term-gl01';

type Wire = Record<string, unknown>;
interface Board {
  tasks: { id: string; title: string; branchIds: string[] }[];
  branches: ({ id: string; taskId: string } & Wire)[];
}

const [endedBranch] = contract<{ dirty: unknown[]; diffStat: unknown }[]>(
  SCENARIO,
  'AdeTaskService.Board#ended-dirty',
);
const [endedSession] = contract<{ sessions: Wire[] }>(
  SCENARIO,
  'AdeTaskService.Sessions#ended-dirty',
).sessions;

const taskId = idOf('Fix login');

function board(): Board {
  const b = structuredClone(contract<Board>('mobile-task', 'http:GET /api/ade/board#task-detail'));
  const task = b.tasks.find((x) => x.id === taskId);
  const br = b.branches.find((x) => x.taskId === taskId);
  if (!task || !br || !endedBranch) throw new Error('fixture missing');
  task.branchIds = [br.id];
  Object.assign(br, { dirty: endedBranch.dirty, diffStat: endedBranch.diffStat });
  return b;
}

const session = (branchId: string, patch: Wire): Wire => ({
  ...endedSession,
  id: 'gl01',
  taskId,
  branchId,
  terminalId: TERMINAL,
  ...patch,
});

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: true };
  server.state.agentInputGlobal = true;
  const b = board();
  server.state.replies.board = b;
  withSession(server, {});
});

function withSession(server: MobileServer, patch: Wire): void {
  const br = board().branches.find((x) => x.taskId === taskId)?.id ?? '';
  server.state.replies.sessions = { sessions: [session(br, patch)] };
}

/** A queued request as the orchestrator flow records it, asked by `asking`. */
function held(asking: string): ApprovalItem {
  const [item] = contract<ApprovalItem[]>('ade-orchestrator', 'ApprovalsService.List#taskCreate');
  if (!item) throw new Error('contract has no approval');
  return { ...item, origin: { ...item.origin, session: asking, task: taskId } };
}

test('contract: a dirty, finished task raises no chip and the branch row shows its diffstat', async ({
  page,
  server,
  app,
}) => {
  withSession(server, { unseen: true });
  await app();
  await page.goto(`${server.url}task/${encodeURIComponent(taskId)}`);
  await expect(page.locator(t('phone-branch-diffstat'))).toHaveText('2 files, +3 −1');
  await expect(page.locator(t('ade-task-status'))).toHaveCount(0);
});

test('contract: a held request lights the session and leaves the answer to Approvals', async ({
  page,
  server,
  app,
}) => {
  withSession(server, { state: 'running', mode: 'tui', unseen: false });
  server.state.agentSessions = [{ terminalId: TERMINAL, cwd: '' }];
  server.state.replies.approvals = [held('gl01')];
  await app();
  await page.goto(`${server.url}task/${encodeURIComponent(taskId)}`);
  await expect(page.locator(t('plan-session'))).toHaveAttribute('data-kind', 'input');
  await expect(page.locator(t('plan-reply'))).toHaveCount(0);
  await expect(page.locator(t('plan-terminal'))).toBeVisible();
});
