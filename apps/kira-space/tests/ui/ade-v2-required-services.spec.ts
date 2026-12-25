import { expect, test, type UiPage } from './fixtures';
import { adeFixture, openBranchRow, openPlan, PLAIN, SCRIPTS } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// Starting a branch asks about required services not running. Contract ade-required-services;
// backend half adeflow TestRequiredServices.

const SCENARIO = 'ade-required-services';
const stopped = contract<unknown>(SCENARIO, 'AdeTaskService.RequiredServices#stopped');

// The contract's ids are normalised; map them onto the fixture board's.
const IDS: Record<string, string> = { '<id:1>': 'repo-api', '<id:2>': 'd_alerts_api' };
const remap = (answer: unknown): unknown =>
  JSON.parse(JSON.stringify(answer), (_k, v) => (typeof v === 'string' ? (IDS[v] ?? v) : v));

const answer = (a: unknown): ControlSnapshot => ({
  channel: IPC.adeTaskRequiredServices,
  response: remap(a),
});

const DEV_DB = { ...PLAIN, id: 'dev-db', name: 'Dev DB' };
const scripts: ControlSnapshot = {
  ...SCRIPTS,
  response: {
    ...(SCRIPTS.response as Record<string, unknown>),
    scripts: [PLAIN, DEV_DB],
  },
};

const preview: ControlSnapshot = {
  channel: IPC.scriptRunsPreview,
  response: {
    kind: 'script',
    missing: [],
    blocker: '',
    secretIssue: '',
    dir: { path: '/wt', mode: 'worktree', base: '/kira', blocker: '', branch: '', pending: false },
    body: 'bun run db',
    prompt: [],
    suffix: '',
    env: [],
    envSkipped: [],
    envSecret: false,
    command: 'bun run db',
    model: '',
    maxBudgetUsd: 0,
    timeout: '',
    tools: [],
    allowedTools: [],
    mcpServers: [],
    hash: 'h1',
    needs: { tasks: [], branches: [] },
    ade: { taskId: 'T_auth', taskTitle: 'Auth', branchId: '', branchLabel: '' },
  },
};

const gate = (page: UiPage) => page.locator(t('ade-services-gate'));

test('a branch Start asks too', async ({ relaunch }) => {
  const sessions = adeFixture<{ sessions: { branchId: string }[] }>('sessions');
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSessions,
      response: {
        ...sessions,
        sessions: sessions.sessions.filter((s) => s.branchId !== 'b_authui'),
      },
    },
    scripts,
    answer(stopped),
  ]);
  const branch = await openBranchRow(page, 'T_auth', 'b_authui');
  await branch.locator(t('ade-start')).click();
  await expect(gate(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(gate(page)).toBeHidden();
  await expect(page.locator(t('ade-dialog'))).toHaveCount(0);
  expect(calls(control, IPC.adeTaskStartBranch)).toHaveLength(0);
});

test('Run on a stopped service drops the start and opens its run dialog', async ({ relaunch }) => {
  const sessions = adeFixture<{ sessions: { branchId: string }[] }>('sessions');
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.adeTaskSessions,
      response: {
        ...sessions,
        sessions: sessions.sessions.filter((s) => s.branchId !== 'b_authui'),
      },
    },
    scripts,
    answer(stopped),
    preview,
  ]);
  const branch = await openBranchRow(page, 'T_auth', 'b_authui');
  await branch.locator(t('ade-start')).click();
  await gate(page).locator(t('ade-services-gate-run')).first().click();
  await expect(page.locator(t('run-dialog'))).toBeVisible();
  await expect(gate(page)).toBeHidden();
  await expect
    .poll(() => (calls(control, IPC.scriptRunsPreview).at(-1)?.args as { taskId?: string })?.taskId)
    .toBe('T_auth');
  expect(calls(control, IPC.adeTaskStartBranch)).toHaveLength(0);
});
