import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defaultLayout } from '@shared/domain/layout';
import type { ContractJson } from '@workbench/testing/ui/contract';
import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { contract } from './contract';
import { calls } from './ipcCalls';
import { IPC } from './ipcChannels';
import { emitEvent } from './mockRuntime';
import type { ControlSnapshot } from './types';

// Fixtures are captures anchored to `FIXED_NOW` (Tue 2026-09-22).
export const FIXED_NOW = 1_790_070_000_000;

const FIXTURE_DIR = resolve(__dirname, '../../fixtures/ade-v2');

/** The stored reply of the first session in contract ade-last-said, call `key`. */
export function lastSaidText(key: 'first' | 'subagent' | 'replaced'): string {
  const said = contract<{ sessions: { lastMessage: string }[] }>(
    'ade-last-said',
    `AdeTaskService.Sessions#${key}`,
  ).sessions[0];
  if (!said) throw new Error('contract has no session');
  return said.lastMessage;
}

/** Fixture sessions with `message` as `tk01`'s last reply at `at`; unchanged when omitted. */
export function sessionsWithReply(
  message?: string,
  at = 1,
): { sessions: Array<Record<string, unknown>> } {
  return {
    sessions: adeFixture<{ sessions: Array<Record<string, unknown> & { id: string }> }>(
      'sessions',
    ).sessions.map((s) =>
      s.id === 'tk01' && message ? { ...s, lastMessage: message, lastMessageAt: at } : s,
    ),
  };
}

export function adeFixture<T = unknown>(name: string): T {
  return JSON.parse(readFileSync(resolve(FIXTURE_DIR, `${name}.json`), 'utf8')) as T;
}

function rgbOf(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

const TOKENS = readFileSync(
  resolve(__dirname, '../../../../../packages/theme/src/tokens.css'),
  'utf8',
);
/** A `--kira-*` colour of the theme, as a computed style reads it. */
export function tokenColour(name: string): string {
  const hex = TOKENS.match(new RegExp(`--kira-${name}:\\s*(#[0-9a-f]{6});`))?.[1];
  if (!hex) throw new Error(`token --kira-${name} missing`);
  return rgbOf(hex);
}

const bandsOf = (suffix: string): string[] =>
  [
    ...TOKENS.matchAll(new RegExp(`--kira-hue-(?!grey)[a-z]+-${suffix}:\\s*(#[0-9a-f]{6});`, 'g')),
  ].map((m) => m[1] as string);
const TASK_BAND = bandsOf('band');
const TASK_BAND_HOVER = bandsOf('band-hover');

export function hueBand(name: string): { rest: string; hover: string } {
  const pick = (suffix: string): string => {
    const m = TOKENS.match(new RegExp(`--kira-hue-${name}-${suffix}:\\s*(#[0-9a-f]{6});`));
    if (!m?.[1]) throw new Error(`hue band ${name}-${suffix} missing`);
    return rgbOf(m[1]);
  };
  return { rest: pick('band'), hover: pick('band-hover') };
}

export function bandOfTask(taskId: string): { rest: string; hover: string } {
  const slot = adeFixture<{ tasks: { id: string; color: number }[] }>('board').tasks.find(
    (x) => x.id === taskId,
  )?.color;
  if (slot === undefined) throw new Error(`fixture task ${taskId} missing`);
  return { rest: rgbOf(TASK_BAND[slot] as string), hover: rgbOf(TASK_BAND_HOVER[slot] as string) };
}

/** Every rest band, as computed colours. */
export const BAND_RGB = TASK_BAND.map(rgbOf);

const NO_PANEL_FORWARD = {
  items: [],
  targets: [],
  unreachable: 0,
  dropped: 0,
  preview: '',
};

const REBASE_PREVIEW = {
  prompt: 'Rebase feat/billing onto origin/main.',
  suffix: 'Report the outcome with finish_step.',
  stack: [],
  blockers: [],
  noOp: false,
};

const REPO_BRANCHES = {
  mainName: 'main',
  previous: '',
  branches: [
    {
      name: 'develop',
      local: true,
      remote: true,
      branchId: '',
      taskId: '',
      taskTitle: '',
      draft: false,
      excluded: '',
    },
  ],
};

function repoRecord(id: string, name: string, order: number, color: string) {
  return {
    id,
    name,
    root: `/tmp/${name}`,
    repoId: `/tmp/${name}`,
    sortOrder: order,
    color,
    createdAt: '2026-01-01T00:00:00.000Z',
    hidden: false,
  };
}

const REPO_RECORDS = [
  repoRecord('repo-web-app', 'acme-customer-dashboard-web-frontend', 1, 'blue'),
  repoRecord('repo-api', 'acme-platform-core-api-service', 2, 'green'),
  repoRecord('repo-mobile', 'acme-mobile-react-native-app', 3, 'violet'),
];

export function archivedTaskFx(taskId = 'H_1', codeRepoId = 'repo-api'): ContractJson {
  const fx = contract<ContractJson>('ade-archived', 'AdeTaskService.ArchivedTask');
  fx.task.id = taskId;
  fx.task.createdAt = FIXED_NOW - 864e5;
  fx.archivedAt = FIXED_NOW - 36e5;
  fx.branches = fx.branches.map((b: ContractJson, i: number) => ({
    ...b,
    id: `${taskId}_b${i}`,
    codeRepoId,
    addedAt: FIXED_NOW - 864e5,
  }));
  fx.task.branchIds = fx.branches.map((b: ContractJson) => b.id);
  return fx;
}

export function adeBoard(edit: (board: AdeBoardFx) => void): AdeBoardFx {
  const board = adeFixture<AdeBoardFx>('board');
  edit(board);
  return board;
}

/** The fixture board with branch row `rowId` replaced by `edit` of it; `after` edits it last. */
export function adeBoardRow(
  rowId: string,
  edit: (cur: AdeBoardFx['branches'][number]) => AdeBoardFx['branches'][number],
  after?: (board: AdeBoardFx) => void,
): AdeBoardFx {
  return adeBoard((b) => {
    const at = b.branches.findIndex((x) => x.id === rowId);
    const cur = b.branches[at];
    if (!cur) throw new Error(`${rowId} missing`);
    b.branches[at] = edit(cur);
    after?.(b);
  });
}

/** The fixture board with `rowId` named, based and tipped from contract row `key` of `scenario`. */
export function contractBoardRow(
  scenario: string,
  key: string,
  rowId: string,
  tip: string,
  extra: Partial<AdeBoardFx['branches'][number]> = {},
  after?: (board: AdeBoardFx) => void,
): AdeBoardFx {
  const [fx] = contract<{ name: string; base: string; baseInferred?: boolean }[]>(
    scenario,
    `AdeTaskService.Board#${key}`,
  );
  if (!fx) throw new Error('contract has no row');
  return adeBoardRow(
    rowId,
    (cur) => ({
      ...cur,
      name: fx.name,
      base: fx.base,
      baseBranchId: '',
      basePendingFrom: '',
      baseInferred: fx.baseInferred,
      tip,
      ...extra,
    }),
    after,
  );
}

/**
 * The fixture board with task T_alerts's repo-api branches replaced by `rows`: the first takes the
 * seeded `d_alerts_api` row, the rest are added after it.
 */
export function alertsApiBoard(rows: AdeBoardFx['branches']): AdeBoardFx {
  return adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === 'T_alerts');
    const api = b.branches.find((x) => x.id === 'd_alerts_api');
    if (!task || !api) throw new Error('T_alerts rows missing');
    // A contract masks `setup` to `{}`; the backend always sends its fields.
    const [first, ...rest] = rows.map((r) => ({
      ...r,
      setup: r.setup && {
        state: 'ready',
        startedAt: 0,
        finishedAt: null,
        exitCode: null,
        note: '',
        ...r.setup,
      },
    }));
    if (!first) throw new Error('contract lacks a branch');
    const own = { taskId: 'T_alerts', codeRepoId: 'repo-api' };
    Object.assign(api, { ...first, ...own, id: 'd_alerts_api' });
    task.branchIds = (task.branchIds as string[]).filter(
      (id) =>
        !b.branches.some(
          (x) => x.id === id && x.codeRepoId === 'repo-api' && id !== 'd_alerts_api',
        ),
    );
    for (const row of rest) {
      (task.branchIds as string[]).push(row.id);
      b.branches.push({ ...row, ...own });
    }
  });
}

interface ContractRowFx {
  id: string;
  name: string;
  setup: Record<string, unknown> | null;
}

/** T_alerts' api rows from a flow contract board (the unnamed row is the web repo's; ids are
 * masked, so rows are told apart by order), and the board control that shows them. */
export function alertsApiContract(scenario: string, key: string) {
  const rows = contract<ContractRowFx[]>(scenario, key).filter((r) => r.name !== '');
  const main = rows.map((r, i) => ({
    state: '',
    ...r,
    id: i === 0 ? 'd_alerts_api' : `b_alerts_api${i + 1}`,
    base: 'main',
  }));
  return { rows, control: [{ channel: IPC.adeTaskBoard, response: alertsApiBoard(main) }] };
}

/** Pads the board to `count` tasks with titled copies of its own, for size-scaled probes. */
export function padTasks(board: AdeBoardFx, count: number): void {
  const base = board.tasks.slice();
  let k = 0;
  while (board.tasks.length < count) {
    const src = base[k % base.length];
    const copy = structuredClone(src) as typeof src;
    copy.id = `${src.id}_x${k}`;
    copy.title = `${String(src.title)} #${k}`;
    board.tasks.push(copy);
    k++;
  }
}

/** The archived-history read the Plan opens with; `edit` changes its entries. */
export function adeHistory(edit: (history: AdeHistoryFx) => void): AdeHistoryFx {
  const history = adeFixture<AdeHistoryFx>('history');
  edit(history);
  return history;
}

export interface AdeHistoryFx {
  history: ({ taskId: string; archivedAt: number } & Record<string, unknown>)[];
}

export const adeBoardSnapshot = (edit: (board: AdeBoardFx) => void): ControlSnapshot => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard(edit),
});

export interface AdeBoardFx {
  tasks: ({ id: string } & Record<string, unknown>)[];
  branches: ({ id: string; setup: Record<string, unknown> | null } & Record<string, unknown>)[];
  [key: string]: unknown;
}

/**
 * Boots into the ade mode with the committed fixtures; `extra` snapshots replace same-channel
 * defaults.
 */
export function adeV2Control(extra: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  const defaults: ControlSnapshot[] = [
    { channel: IPC.windowsEnsure, response: { mode: 'ade' } },
    { channel: IPC.codeWorkspaceListRepos, response: REPO_RECORDS },
    { channel: IPC.adeTaskBoard, response: adeFixture('board') },
    { channel: IPC.approvalsList, response: [] },
    { channel: IPC.terminalClaim, error: { code: 'E_CONTRACT', message: 'nothing to claim' } },
    { channel: IPC.terminalResize, response: null },
    { channel: IPC.adeTaskHistory, response: adeFixture('history') },
    { channel: IPC.adeTaskChangeRequests, response: adeFixture('change-requests') },
    { channel: IPC.gitHostProviders, response: adeFixture('host-providers') },
    { channel: IPC.adeTaskWorkflows, response: adeFixture('workflows') },
    { channel: IPC.adeTaskRepos, response: adeFixture('repos') },
    { channel: IPC.adeTaskSetPlan },
    { channel: IPC.adeTaskFilesLaunchers, response: contract('ade-task-files', 'launchers') },
    { channel: IPC.adeTaskFileReveal },
    { channel: IPC.adeTaskFileOpenInEditor },
    { channel: IPC.adeTaskShelveTask },
    { channel: IPC.adeTaskCaptureTask, response: adeFixture('task') },
    { channel: IPC.adeTaskUpdateTask, response: adeFixture('task') },
    { channel: IPC.adeTaskAddTaskRepo, response: adeFixture('branch') },
    { channel: IPC.adeTaskCandidateBranches, response: { branches: [] } },
    {
      channel: IPC.adeTaskAddExistingBranch,
      response: { task: adeFixture('task'), branch: adeFixture('branch') },
    },
    {
      channel: IPC.adeTaskPlaybookText,
      response: contract('ade-playbooks', 'AdeTaskService.PlaybookText#new'),
    },
    {
      channel: IPC.adeTaskSavePlaybook,
      response: contract('ade-playbooks', 'AdeTaskService.SavePlaybook#edited'),
    },
    {
      channel: IPC.adeTaskImportPlaybook,
      response: contract('ade-playbooks', 'AdeTaskService.ImportPlaybook#markdown'),
    },
    {
      channel: IPC.adeTaskNewPlaybook,
      response: contract('ade-playbooks', 'AdeTaskService.NewPlaybook'),
    },
    { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/config/repos', files: [] } },
    {
      channel: IPC.repoConfigFile,
      response: contract('repo-config-file', 'RepoConfigService.SaveFile'),
    },
    {
      channel: IPC.repoConfigSaveFile,
      response: contract('repo-config-file', 'RepoConfigService.SaveFile'),
    },
    // A decode of the file above; a spec that edits the form mocks its own answers.
    {
      channel: IPC.repoConfigForm,
      response: { problem: null, text: '', value: { path: '' } },
    },
    { channel: IPC.adeTaskAddFolder, response: adeFixture('folder-import') },
    {
      channel: IPC.adeTaskSetFolderWatch,
      response: adeFixture<{ folders: unknown[] }>('repos').folders[0],
    },
    { channel: IPC.adeTaskRemoveFolder },
    { channel: IPC.codeWorkspaceImportRepo, response: REPO_RECORDS[0] },
    { channel: IPC.adeTaskHandovers, response: { handovers: [] } },
    {
      channel: IPC.adeTaskTimeline,
      response: {
        events: [],
        steps: [],
        stepsText: '',
        current: '',
        waitingOn: '',
        closed: 0,
        total: 0,
        playbook: '',
        playbookFound: false,
      },
    },
    { channel: IPC.adeTaskProofs, response: { proofs: [] } },
    { channel: IPC.adeTaskDbAudit, response: { entries: [], total: 0 } },
    { channel: IPC.adeTaskUpdateHandover },
    { channel: IPC.adeTaskDismissHandover },
    { channel: IPC.adeTaskPanelForward, response: NO_PANEL_FORWARD },
    { channel: IPC.adeTaskForwardPanelEdits },
    { channel: IPC.adeTaskDismissPanelEdits },
    { channel: IPC.adeTaskArtifacts, response: { artifacts: [], gaps: [] } },
    { channel: IPC.adeTaskAddLink, response: { filed: 'stored', kind: 'link', artifact: null } },
    { channel: IPC.adeTaskEditLink, response: { filed: 'stored', kind: 'link', artifact: null } },
    { channel: IPC.adeTaskRemoveArtifact },
    { channel: IPC.adeTaskDismissFoundLink },
    { channel: IPC.adeTaskDetailsFolder, response: { path: '/tmp/kira/tasks/t1' } },
    { channel: IPC.adeTaskRetrySetup },
    { channel: IPC.adeTaskReadLog, response: adeFixture('log-page') },
    { channel: IPC.adeTaskSessions, response: adeFixture('sessions') },
    { channel: IPC.adeTaskMarkSessionSeen, response: false },
    { channel: IPC.adeTaskTakeOver, response: adeFixture('launch') },
    { channel: IPC.adeTaskRestartSession, response: adeFixture('launch') },
    { channel: IPC.adeTaskCloseSession, response: null },
    { channel: IPC.adeTaskStartBranch, response: adeFixture('launch') },
    { channel: IPC.adeTaskStartAdHoc, response: adeFixture('launch') },
    { channel: IPC.adeTaskStartTask, response: adeFixture('launch') },
    { channel: IPC.adeTaskSend },
    { channel: IPC.adeTaskFocusSession, response: true },
    { channel: IPC.adeTaskArchiveRisk, response: adeFixture('archive-risk') },
    { channel: IPC.adeTaskRequiredServices, response: { items: [] } },
    { channel: IPC.adeTaskArchiveTask },
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx() },
    { channel: IPC.adeTaskRestoreTask, response: adeFixture('task') },
    { channel: IPC.adeTaskRecordMerge },
    { channel: IPC.adeTaskBeginMerge },
    { channel: IPC.adeTaskEndMerge },
    { channel: IPC.adeTaskSetQueuedAfter },
    { channel: IPC.adeTaskRebasePreview, response: REBASE_PREVIEW },
    { channel: IPC.adeTaskAskOrchestrator, response: { delivered: false, noOp: false } },
    { channel: IPC.adeTaskSetBranchBase },
    { channel: IPC.adeTaskSetBranchTemp },
    { channel: IPC.adeTaskSetTaskBranch, response: adeFixture('branch') },
    { channel: IPC.adeTaskUpdateTaskRepo, response: adeFixture('branch') },
    { channel: IPC.adeTaskRemoveTaskBranch },
    { channel: IPC.adeTaskRemoveTaskRepo },
    { channel: IPC.adeTaskRepoBranches, response: REPO_BRANCHES },
    { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  ];
  return withOverrides(defaults, extra);
}

export async function openPlan(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  extra: readonly ControlSnapshot[] = [],
): Promise<KiraApp> {
  const app = await relaunch({ control: adeV2Control(extra), clockTime: FIXED_NOW });
  await app.window.locator('[data-testid="ade-plan"]').waitFor();
  return app;
}

export async function revealHead(page: UiPage, taskId: string, testid: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${taskId}"]`);
  await card.locator('[data-testid="ade-card-head"]').hover();
  await expect(card.locator(`[data-testid="${testid}"]`).first()).toBeVisible();
}

export async function revealRow(
  page: UiPage,
  branchId: string,
  scope: 'board' | 'panel',
  testid: string,
): Promise<void> {
  const row = page.locator(
    scope === 'board'
      ? `[data-testid="ade-branch-row"][data-branch-id="${branchId}"]`
      : `[data-testid="ade-task-branch"][data-branch-id="${branchId}"]`,
  );
  await row.hover();
  await expect(row.locator(`[data-testid="${testid}"]`).first()).toBeVisible();
}

export async function selectTask(page: UiPage, id: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${id}"]`);
  await card.locator('[data-testid="ade-card-head"]').click();
  await expect(card).toHaveAttribute('aria-current', 'true');
}

export async function openSessions(page: UiPage, taskId: string): Promise<void> {
  await selectTask(page, taskId);
  await expect(page.locator('[data-testid="ade-sessions-tab"]')).toBeVisible();
}

/** A stored layout with the side panel this wide. */
export const sideAt = (sideWidth: number): ControlSnapshot => ({
  channel: IPC.layoutGetAll,
  response: {
    ...defaultLayout,
    panel: { ...defaultLayout.panel, ade: { ...defaultLayout.panel.ade, sideWidth } },
  },
});

/** Shows the side panel when hidden, then its Details or Activity tab. */
export async function showSide(page: UiPage, tab: 'main' | 'activity'): Promise<void> {
  const strip = page.locator(`[data-testid="ade-panel-tab-${tab}"]`);
  if ((await strip.count()) === 0) await page.locator('[data-testid="ade-side-toggle"]').click();
  await strip.click();
}

type CallLog = Parameters<typeof calls>[0];

/** The launch opened one agent terminal running `command`, and the task's sessions show. */
export async function expectAgentLaunched(page: UiPage, control: CallLog, command: unknown) {
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.terminalOpen)[0]?.args).toMatchObject({
    launchKind: 'agent',
    command,
  });
  await expect(page.locator('[data-testid="ade-sessions-tab"]')).toBeVisible();
}

/** A refused launch shows `text` in the panel action error and a toast, and opens no terminal. */
export async function expectLaunchRefused(page: UiPage, control: CallLog, text: string) {
  await expect(page.getByTestId('ade-panel-action-error')).toContainText(text);
  await expect(page.locator('[data-sonner-toast]')).toContainText(text);
  expect(calls(control, IPC.terminalOpen)).toHaveLength(0);
}

/** Opens the launch menu from the session button: through New session when the task has a list. */
export async function openLaunchMenu(page: UiPage): Promise<void> {
  await page.locator('[data-testid="ade-sessions-menu-trigger"]').click();
  const row = page.locator('[data-testid="ade-sessions-new"]');
  const menu = page.locator('[data-testid="context-menu"]');
  await expect.poll(async () => (await row.count()) + (await menu.count())).toBeGreaterThan(0);
  if ((await row.count()) > 0) await row.click();
}

/** The plan with `sessions` on the task and its sessions menu open. */
export async function openSessionsMenu(
  relaunch: Parameters<typeof openPlan>[0],
  sessions: unknown[],
  taskId = 'T_bill',
): Promise<UiPage> {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: { sessions } },
  ]);
  await openSessions(page, taskId);
  await page.locator('[data-testid="ade-sessions-menu-trigger"]').click();
  return page;
}

export function bandOf(page: UiPage, day: number) {
  return page.locator(`[data-testid="ade-day-band"][data-ade-day="${day}"]`);
}

export async function emitSessions(page: UiPage): Promise<void> {
  await emitEvent(page, IPC.adeTaskSessionsChanged, null);
}

export async function emitOpenSession(
  page: UiPage,
  event: { taskId: string; sessionId: string },
): Promise<void> {
  await emitEvent(page, IPC.adeTaskOpenSession, event);
}

export async function emitAgentEvent(
  page: UiPage,
  terminalId: string,
  event: string,
  cwd = '',
  extra: { agentId?: string; background?: number } = {},
): Promise<void> {
  await emitEvent(page, IPC.agentEvent, {
    terminalId,
    event,
    sessionId: '',
    cwd,
    toolName: '',
    toolUseId: '',
    notificationType: '',
    message: '',
    source: '',
    reason: '',
    lastAssistantMessage: '',
    agentId: extra.agentId ?? '',
    background: extra.background ?? 0,
  });
}

export async function emitAgentSessions(
  page: UiPage,
  terminalIds: readonly string[],
): Promise<void> {
  await emitEvent(page, IPC.agentSessions, {
    sessions: terminalIds.map((terminalId) => ({ terminalId, cwd: '' })),
  });
}

export async function gotoAdeRepos(page: UiPage): Promise<void> {
  await page.locator('[data-testid="mode-tab"][data-mode="ade"]').click();
  await page.locator('[data-testid="ade-tab-repos"]').click();
  await page.locator('[data-testid="ade-repos"]').waitFor();
}

/** Boots into the Repositories page. */
export async function openAdeRepos(
  relaunch: Parameters<typeof openPlan>[0],
  extra: readonly ControlSnapshot[] = [],
) {
  const app = await openPlan(relaunch, extra);
  await app.window.locator('[data-testid="ade-tab-repos"]').click();
  await app.window.locator('[data-testid="ade-repos"]').waitFor();
  return app;
}

/** Boots into the Workflows tab. */
export async function openWorkflows(
  relaunch: Parameters<typeof openPlan>[0],
  extra: readonly ControlSnapshot[] = [],
) {
  const app = await openPlan(relaunch, extra);
  await app.window.locator('[data-testid="ade-tab-workflows"]').click();
  await app.window.locator('[data-testid="ade-workflows"]').waitFor();
  return app;
}

function script(id: string, name: string, kind: 'script' | 'smart', command: string) {
  return {
    id,
    kind,
    name,
    command,
    params: [],
    smart:
      kind === 'smart'
        ? {
            model: 'sonnet',
            maxBudgetUsd: 1,
            noCostCap: false,
            timeout: '15m',
            tools: [],
            bashPatterns: [],
            mcp: [],
          }
        : null,
    workingDir: '',
    dirMode: 'kira',
    useAdeDir: true,
    schedule: null,
    savedSecrets: [],
    color: 'none',
    collection: '',
    sortOrder: 0,
    createdAt: '2026-01-01T00:00:00.000Z',
    updatedAt: '2026-01-01T00:00:00.000Z',
    environment: '',
    mcp: null,
  };
}

/** A channel in `extra` replaces every default snapshot of that channel. */
function withOverrides(
  defaults: readonly ControlSnapshot[],
  extra: readonly ControlSnapshot[],
): ControlSnapshot[] {
  const overridden = new Set(extra.map((s) => s.channel));
  return [...defaults.filter((s) => !overridden.has(s.channel)), ...extra];
}

export const SMART = script('smart-1', 'Review diff', 'smart', 'Review {branch} of {task}.');
export const PLAIN = script('plain-1', 'Lint', 'script', 'bun run lint');

export const SCRIPTS: ControlSnapshot = {
  channel: IPC.customScriptsList,
  response: {
    dir: '/home/test/runs',
    collections: [],
    scripts: [PLAIN, SMART],
    problems: [],
    secretStorage: { available: true, backend: 'keychain', insecureFallback: false, reason: null },
  },
};

export async function openTask(page: UiPage, id: string): Promise<void> {
  await selectTask(page, id);
  await page.locator('[data-testid="ade-main-tab"]').waitFor();
}

/** Opens the task and returns the branch's Details row. */
export async function openBranchRow(
  page: UiPage,
  taskId: string,
  branchId: string,
): Promise<UiLocator> {
  await openTask(page, taskId);
  return page.locator(`[data-testid="ade-task-branch"][data-branch-id="${branchId}"]`);
}

/** Opens the task and hovers the branch's Details row; resolves its tooltip. */
export async function openBranchTip(
  page: UiPage,
  taskId: string,
  branchId: string,
): Promise<UiLocator> {
  await openTask(page, taskId);
  await page
    .locator(
      `[data-testid="ade-task-branch"][data-branch-id="${branchId}"] [data-testid="ade-branch-name"]`,
    )
    .hover();
  const tip = page.locator('[data-testid="ade-branch-tip"]').first();
  await expect(tip).toBeVisible();
  return tip;
}

export async function openActivity(page: UiPage, id = 'T_alerts'): Promise<void> {
  await openTask(page, id);
  await page.locator('[data-testid="ade-panel-tab-activity"]').click();
  await expect(page.locator('[data-testid="ade-activity-tab"]')).toBeVisible();
}

/** Finds archived task `H_1` and opens its Activity. */
export async function openArchivedActivity(page: UiPage): Promise<void> {
  await page.locator('[data-testid="ade-archived-find"]').click();
  await page.locator('[data-testid="ade-archived-find-option-H_1"]').click();
  await page.locator('[data-testid="ade-panel-tab-activity"]').click();
}

export const FILES_TASK = 'T_cart';
export const FILES_BRANCH = 'b_cart';

interface FileSearchFx {
  [path: string]: number[];
}

export function taskFilesControl(extra: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  const defaults: ControlSnapshot[] = [
    {
      channel: IPC.adeTaskFiles,
      args: { branchId: FILES_BRANCH, dir: '' },
      response: contract('ade-task-files', 'list'),
    },
    {
      channel: IPC.adeTaskFiles,
      args: { branchId: FILES_BRANCH, dir: 'src' },
      response: contract('ade-task-files', 'list#src'),
    },
    { channel: IPC.adeTaskFilesStatus, response: contract('ade-task-files', 'status') },
    { channel: IPC.adeTaskFilesFind, response: contract('ade-task-files', 'find') },
    {
      channel: IPC.adeTaskFileRead,
      args: { branchId: FILES_BRANCH, path: 'README.md' },
      response: contract('ade-task-files', 'read'),
    },
    { channel: IPC.adeTaskFilesSearch, response: { searchId: 'search-1' } },
    { channel: IPC.adeTaskFileReveal },
    { channel: IPC.adeTaskFileOpenInEditor },
    { channel: IPC.adeTaskFilesLaunchers, response: contract('ade-task-files', 'launchers') },
  ];
  return withOverrides(defaults, extra);
}

/** Per-folder listing snapshots of one branch; a name ending in "/" is a folder. */
export function taskDirSnaps(
  branchId: string,
  dirs: Record<string, string[]>,
  root = '/tmp/wt',
): ControlSnapshot[] {
  return Object.entries(dirs).map(([dir, names]) => ({
    channel: IPC.adeTaskFiles,
    args: { branchId, dir },
    response: {
      entries: names.map((n) => ({ name: n.replace(/\/$/, ''), dir: n.endsWith('/') })),
      truncated: false,
      root,
      main: false,
    },
  }));
}

/** Per-folder snapshots for a flat list of file paths: every ancestor folder is listed. */
export function taskDirSnapsOfPaths(
  branchId: string,
  paths: readonly string[],
  root = '/tmp/wt',
): ControlSnapshot[] {
  const dirs: Record<string, Set<string>> = { '': new Set() };
  for (const p of paths) {
    const parts = p.split('/');
    let dir = '';
    for (let i = 0; i < parts.length; i++) {
      const last = i === parts.length - 1;
      dirs[dir] ??= new Set();
      dirs[dir].add(last ? parts[i] : `${parts[i]}/`);
      dir = dir ? `${dir}/${parts[i]}` : parts[i];
    }
  }
  return taskDirSnaps(
    branchId,
    Object.fromEntries(Object.entries(dirs).map(([d, names]) => [d, [...names]])),
    root,
  );
}

export function taskSearchEvent(searchId = 'search-1') {
  const hits = contract<FileSearchFx>('ade-task-files', 'search');
  const files = Object.entries(hits).map(([path, lines]) => ({
    path,
    truncated: false,
    matches: lines.map((line) => ({
      line,
      column: 5,
      endColumn: 11,
      preview: 'the needle is here',
      previewMatchStart: 4,
      previewMatchEnd: 10,
      truncatedStart: false,
      truncatedEnd: false,
    })),
  }));
  const matches = files.reduce((n, f) => n + f.matches.length, 0);
  return {
    searchId,
    seq: 0,
    files,
    done: true,
    stats: {
      filesScanned: files.length,
      filesMatched: files.length,
      filesSkipped: 0,
      matches,
      truncated: false,
    },
  };
}

export async function openFilesWindow(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  control: readonly ControlSnapshot[] = taskFilesControl(),
  taskId = FILES_TASK,
  branchId?: string,
  open?: { path: string; line?: number },
): Promise<KiraApp> {
  // One window per branch row: the task's first row unless the caller names another.
  const row =
    branchId ??
    adeFixture<{ tasks: { id: string; branchIds: string[] }[] }>('board').tasks.find(
      (x) => x.id === taskId,
    )?.branchIds[0] ??
    '';
  const target = {
    ...contract<{ taskId: string; branchId: string }>('ade-task-files', 'window'),
    taskId,
    branchId: row,
    ...(open ? { open } : {}),
  };
  const app = await relaunch({
    control: adeV2Control([
      ...control,
      { channel: IPC.adeTaskFilesWindowTarget, response: target },
    ]),
    clockTime: FIXED_NOW,
  });
  await app.window.locator('[data-testid="ade-files-window"]').waitFor();
  return app;
}

export async function openTaskFile(page: UiPage, path: string): Promise<void> {
  await page.locator(`[data-testid="ade-files-row"][data-path="${path}"]`).click();
  await expect(page.locator(`[data-testid="ade-files-viewer"][data-path="${path}"]`)).toBeVisible();
}

const setupId = (id: string) => `[data-testid="${id}"]`;

const logPage = (kind: 'run' | 'setup', id: string, lines: string[], stream: string) => ({
  kind,
  id,
  chunks: lines.map((text, i) => ({
    seq: i + 1,
    at: 1790066880000 + i * 1000,
    stream,
    text: `${text}\n`,
  })),
  nextSeq: lines.length + 1,
  done: true,
  truncated: false,
});

export const setupLog = (lines: string[], stream: string) =>
  logPage('setup', 'b_searchui', lines, stream);

export async function openSetup(page: UiPage): Promise<void> {
  await page.locator('[data-testid="ade-branch-row"][data-branch-id="b_searchui"]').first().click();
  await expect(page.locator(setupId('ade-worktree-setup'))).toBeVisible();
}

/** Opens the plan with branch b_searchui in setup `state` and `lines` as its setup log. */
export async function openSetupLog(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  state: 'running' | 'failed',
  lines: string[],
): Promise<UiLocator> {
  const board = adeBoard((b) => {
    const row = b.branches.find((x) => x.id === 'b_searchui');
    if (row)
      row.setup = {
        state,
        startedAt: 1790067000000,
        finishedAt: null,
        exitCode: null,
        note: '',
      };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskReadLog, response: setupLog(lines, 'stdout') },
  ]);
  await openSetup(page);
  return page.locator(setupId('ade-worktree-setup')).locator(setupId('ade-run-log'));
}

/** Turns the Details Timeline toggle on; it persists per device, so click only when off. */
export async function showDetailsTimeline(page: UiPage): Promise<void> {
  const toggle = page.locator('[data-testid="ade-details-timeline-toggle"]');
  if ((await toggle.getAttribute('aria-pressed')) !== 'true') await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
}

/**
 * Boots the plan with these fixture sessions live on a terminal. A TUI session's activity comes
 * from agent hook events, so each gets one: Notification asks for input, UserPromptSubmit works.
 */
export async function openPlanWithTuiActivity(
  relaunch: Parameters<typeof openPlan>[0],
  events: Readonly<Record<string, 'Notification' | 'UserPromptSubmit'>>,
): Promise<KiraApp> {
  const fx = adeFixture<{ sessions: { id: string; terminalId: string }[] }>('sessions');
  const sessions = fx.sessions.map((s) =>
    s.id in events ? { ...s, terminalId: `term-${s.id}` } : s,
  );
  const app = await openPlan(relaunch, [{ channel: IPC.adeTaskSessions, response: { sessions } }]);
  const terminals = sessions.filter((s) => s.id in events).map((s) => s.terminalId);
  await emitAgentSessions(app.window, terminals);
  for (const [id, event] of Object.entries(events)) {
    await emitAgentEvent(app.window, `term-${id}`, event);
  }
  return app;
}

export const adeCard = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
export const adeHead = (id: string) => `${adeCard(id)} [data-testid="ade-card-head"]`;
export const menuItem = (id: string) => `[data-testid="menu-item-${id}"]`;

/** A task whose Details has everything long: names, several environments, failures and steps. */
export function crowdedDetails(taskId = 'T_bill'): ControlSnapshot[] {
  const deploy = (env: string, status: string, error = '') => ({
    env,
    deployedSha: '33cc44d',
    checkedAt: FIXED_NOW - 36e5,
    status,
    missingCommits: status === 'stale' ? 12 : 0,
    note: '',
    error,
  });
  const integration = (target: string, status: string) => ({
    target,
    status,
    note: '',
    recorded: false,
  });
  const board = adeBoard((b) => {
    const task = b.tasks.find((x) => x.id === taskId);
    const parent = b.tasks.find((x) => x.id === 'T_auth');
    const child = b.tasks.find((x) => x.id === 'T_cart');
    if (!task || !parent || !child) throw new Error('fixture tasks missing');
    Object.assign(parent, {
      title: 'Move every billing flow onto the usage metering service before the fourth quarter',
    });
    Object.assign(task, {
      parentId: parent.id,
      waitingOn: 'the payments team to confirm the invoice line rounding rules',
    });
    Object.assign(child, {
      parentId: task.id,
      title: 'Stabilise the cart total test that fails under parallel runs on the build machine',
      step: 'Review the handover notes',
    });
    for (const branch of b.branches.filter((x) => x.taskId === taskId)) {
      Object.assign(branch, {
        name: `feature/${branch.id.slice(2)}-usage-billing-invoice-line-rounding-and-export`,
        remoteTip: branch.tip,
        deployments: [
          deploy('development-europe', 'deployed'),
          deploy('staging-europe', 'stale'),
          deploy('production-north-america', 'stale', 'The deploy check timed out.'),
        ],
        integration: [
          integration('develop', 'merged'),
          integration('release/2026-q4-hardening', 'stale'),
        ],
      });
    }
  });
  const step = (name: string, mark: string, extra: Record<string, unknown> = {}) => ({
    name,
    mark,
    repeats: 1,
    closed: 0,
    ...extra,
  });
  const link = (id: string, kind: string, title: string, url: string, status: string) => ({
    createdAt: FIXED_NOW - 36e5,
    id,
    kind,
    ref: id,
    repo: 'acme-platform-core-api-service',
    sessionId: '',
    source: 'host',
    status,
    title,
    url,
    category: kind,
    face: {
      host: new URL(url).host,
      hostKind: 'web',
      primary: title,
      mono: false,
      secondary: '',
    },
  });
  const artifacts = [
    link(
      'a_pr',
      'changeRequest',
      'Meter every usage event before the invoice totals are rounded',
      'https://github.com/acme/api/pull/218',
      'open',
    ),
    link(
      'a_issue',
      'issue',
      'PAY-102-usage-billing-invoice-line-rounding-rules',
      'https://acme-platform-engineering.atlassian.net/browse/PAY-102',
      'open',
    ),
  ];
  return [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskArtifacts, response: { artifacts, gaps: [] } },
    {
      channel: IPC.adeTaskTimeline,
      response: {
        events: [],
        steps: [
          step('Write the specification and agree it with the payments team', 'done'),
          step('Implement the metering pipeline and the invoice export', 'current', {
            goal: 'Every paid order reaches the invoice with its usage lines.',
            repeats: 3,
            onFail: 'Write the specification and agree it with the payments team',
            steps: [step('Run the end-to-end suite against the staging database', 'failed')],
          }),
          step('Review', 'pending'),
        ],
        stepsText: '',
        current: 'Implement',
        waitingOn: '',
        closed: 1,
        total: 3,
        playbook: 'ship',
        playbookFound: true,
      },
    },
  ];
}
