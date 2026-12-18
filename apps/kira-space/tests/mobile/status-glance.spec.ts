import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { idOf } from './support/taskRoute';

// Frontend half of adeflow TestStatusGlanceEndedDirty: the same ended-and-dirty branch, read on
// the phone.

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
  server.state.replies.sessions = {
    sessions: [session(b.branches.find((x) => x.taskId === taskId)?.id ?? '', {})],
  };
});

test('contract: dirty files after the session ended wait as uncommitted work, without a button, and the branch row shows its diffstat', async ({
  page,
  server,
  app,
}) => {
  await app();
  await page.goto(`${server.url}task/${encodeURIComponent(taskId)}`);
  const need = page.locator(`${t('task-needs')}[data-kind="uncommitted"]`);
  await expect(need).toContainText('uncommitted file');
  await expect(need.locator(t('needs-terminal'))).toHaveCount(0);
  await expect(need.locator(t('needs-reply'))).toHaveCount(0);
  await expect(page.locator(t('ade-task-status')).first()).toHaveText('Uncommitted work');
  await expect(page.locator(t('phone-branch-diffstat'))).toHaveText('2 files, +3 −1');
});

test('a finished session nobody viewed waits as finished, with a Terminal link', async ({
  page,
  server,
  app,
}) => {
  const br = board().branches.find((x) => x.taskId === taskId)?.id ?? '';
  server.state.replies.sessions = { sessions: [session(br, { unseen: true })] };
  await app();
  await page.goto(`${server.url}task/${encodeURIComponent(taskId)}`);
  const need = page.locator(`${t('task-needs')}[data-kind="finished"]`);
  await expect(need).toContainText('not viewed yet');
  await expect(need.locator(t('needs-terminal'))).toBeVisible();
});

test('a busy session with no hook event for 30 minutes waits as no recent activity, with a Terminal link', async ({
  page,
  server,
  app,
}) => {
  const br = board().branches.find((x) => x.taskId === taskId)?.id ?? '';
  server.state.replies.sessions = {
    sessions: [session(br, { state: 'running', mode: 'tui', unseen: false })],
  };
  server.state.agentSessions = [{ terminalId: TERMINAL, cwd: '' }];
  await app();
  await page.goto(`${server.url}task/${encodeURIComponent(taskId)}`);
  const need = page.locator(`${t('task-needs')}[data-kind="idle long"]`);
  await expect(page.locator(t('task-title'))).toBeVisible();
  const prompt = {
    terminalId: TERMINAL,
    event: 'UserPromptSubmit',
    sessionId: '',
    cwd: '',
    toolName: '',
    toolUseId: '',
    notificationType: '',
    message: '',
    source: '',
    reason: '',
    lastAssistantMessage: '',
    agentId: '',
    background: 0,
  };
  await expect(async () => {
    server.emit('kira:agent:event', prompt);
    await expect(page.locator('[data-activity="working"]').first()).toBeVisible({ timeout: 500 });
  }).toPass();
  await expect(need).toHaveCount(0);
  await page.clock.fastForward(31 * 60_000);
  await expect(need).toContainText('no activity');
  await expect(need.locator(t('needs-terminal'))).toBeVisible();
});
