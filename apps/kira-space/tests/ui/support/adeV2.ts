import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, type Page } from '@playwright/test';
import type { ContractJson } from '@workbench/testing/ui/contract';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { contract } from './contract';
import { calls } from './ipcCalls';
import { IPC } from './ipcChannels';
import { emitWailsEvent } from './mockRuntime';
import type { ControlSnapshot } from './types';

// The ade v2 fixtures are the P143 captures; `FIXED_NOW` is the day they are anchored to
// (Tue 2026-09-22), so band labels and relative times match the committed data.
export const FIXED_NOW = 1_790_070_000_000;

const FIXTURE_DIR = resolve(__dirname, '../../fixtures/ade-v2');

export function adeFixture<T = unknown>(name: string): T {
  return JSON.parse(readFileSync(resolve(FIXTURE_DIR, `${name}.json`), 'utf8')) as T;
}

/** `rgb(r, g, b)` of a `#rrggbb` hex, as `getComputedStyle` prints it. */
export function rgbOf(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

// Band hex per slot, read from the hue block in tokens.css (slot order = block order, guarded by
// tests/unit/colour-palette.spec.ts).
const TOKENS = readFileSync(
  resolve(__dirname, '../../../../../packages/theme/src/tokens.css'),
  'utf8',
);
const bandsOf = (suffix: string): string[] =>
  [
    ...TOKENS.matchAll(new RegExp(`--kira-hue-(?!grey)[a-z]+-${suffix}:\\s*(#[0-9a-f]{6});`, 'g')),
  ].map((m) => m[1] as string);
const TASK_INK = [...TOKENS.matchAll(/--kira-hue-(?!grey)[a-z]+:\s*(#[0-9a-f]{6});/g)].map(
  (m) => m[1] as string,
);
const TASK_BAND = bandsOf('band');
const TASK_BAND_HOVER = bandsOf('band-hover');

/** Computed rest and hover band of an identity hue (`--kira-hue-<name>-band[-hover]`). */
export function hueBand(name: string): { rest: string; hover: string } {
  const pick = (suffix: string): string => {
    const m = TOKENS.match(new RegExp(`--kira-hue-${name}-${suffix}:\\s*(#[0-9a-f]{6});`));
    if (!m?.[1]) throw new Error(`hue band ${name}-${suffix} missing`);
    return rgbOf(m[1]);
  };
  return { rest: pick('band'), hover: pick('band-hover') };
}

/** Computed ink of a task status colour (`--kira-task-status-<name>`). */
export function statusInk(name: string): string {
  const m = TOKENS.match(new RegExp(`--kira-task-status-${name}:\\s*(#[0-9a-f]{6});`));
  if (!m?.[1]) throw new Error(`status colour ${name} missing`);
  return rgbOf(m[1]);
}

/** Computed header band of a fixture task: rest and hover/selected. */
export function bandOfTask(taskId: string): { rest: string; hover: string } {
  const slot = adeFixture<{ tasks: { id: string; color: number }[] }>('board').tasks.find(
    (x) => x.id === taskId,
  )?.color;
  if (slot === undefined) throw new Error(`fixture task ${taskId} missing`);
  return { rest: rgbOf(TASK_BAND[slot] as string), hover: rgbOf(TASK_BAND_HOVER[slot] as string) };
}

/** Computed ink of a fixture task's colour slot, the card edge colour. */
export function inkOfTask(taskId: string): string {
  const slot = adeFixture<{ tasks: { id: string; color: number }[] }>('board').tasks.find(
    (x) => x.id === taskId,
  )?.color;
  if (slot === undefined) throw new Error(`fixture task ${taskId} missing`);
  return rgbOf(TASK_INK[slot] as string);
}

/** Every rest band, as computed colours. */
export const BAND_RGB = TASK_BAND.map(rgbOf);

/** A task with no pending panel edits: the forward bar stays hidden. */
const NO_PANEL_FORWARD = {
  stepId: '',
  stepName: '',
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

function firstWorkflow(): unknown {
  return adeFixture<{ workflows: unknown[] }>('workflows').workflows[0];
}

/** `ade-archived` contract answer of `ArchivedTask` ('live' = host answered, 'snapshot' = stored PR),
 *  placed on the board's archived task `taskId`/`codeRepoId` and given real ids and times. */
export function archivedTaskFx(
  taskId = 'H_1',
  source: 'live' | 'snapshot' = 'live',
  codeRepoId = 'repo-api',
): ContractJson {
  const fx = contract<ContractJson>('ade-archived', `AdeTaskService.ArchivedTask#${source}`);
  fx.task.id = taskId;
  fx.task.createdAt = FIXED_NOW - 864e5;
  fx.archivedAt = FIXED_NOW - 36e5;
  fx.statuses = fx.statuses.map((s: ContractJson, i: number) => ({
    ...s,
    id: ['todo', 'in-progress', 'in-review', 'done'][i],
  }));
  fx.repos = fx.repos.map((r: ContractJson) => ({ ...r, codeRepoId }));
  fx.branches = fx.branches.map((b: ContractJson, i: number) => ({
    ...b,
    id: `${taskId}_b${i}`,
    codeRepoId,
    addedAt: FIXED_NOW - 864e5,
    archivedAt: FIXED_NOW - 36e5,
  }));
  fx.task.branchIds = fx.branches.map((b: ContractJson) => b.id);
  return fx;
}

/** The committed board with `edit` applied to a copy, for a spec that needs another task state. */
export function adeBoard(edit: (board: AdeBoardFx) => void): AdeBoardFx {
  const board = adeFixture<AdeBoardFx>('board');
  edit(board);
  return board;
}

/** The board snapshot of `adeBoard(edit)`, for a spec's `openPlan` extras. */
export const adeBoardSnapshot = (edit: (board: AdeBoardFx) => void): ControlSnapshot => ({
  channel: IPC.adeTaskBoard,
  response: adeBoard(edit),
});

/** T_alerts at `step` of the standard workflow with no branch of its own. */
export function alertsWithoutRepo(step: string, runs: Record<string, unknown>[] = []) {
  return (b: AdeBoardFx): void => {
    const alerts = b.tasks.find((x) => x.id === 'T_alerts');
    if (!alerts) throw new Error('fixture tasks missing');
    alerts.entryStepId = step;
    alerts.workflowId = 'standard';
    alerts.branchIds = [];
    alerts.runs = runs;
    b.branches = b.branches.filter((x) => x.taskId !== 'T_alerts');
  };
}

/** Fields of `board.json` the specs edit; the rest passes through untyped. */
export interface AdeBoardFx {
  tasks: ({
    id: string;
    entryStepId: string;
    workflowId: string;
    runs: Record<string, unknown>[];
  } & Record<string, unknown>)[];
  branches: ({ id: string; setup: Record<string, unknown> | null } & Record<string, unknown>)[];
  [key: string]: unknown;
}

/** The library step the step-save calls answer with. */
function libraryStep(): unknown {
  return contract('ade-step-library', 'AdeTaskService.SaveStep#ok');
}

/** Boots straight into the ade mode with the committed board, PR, workflow and repo fixtures;
 *  `extra` snapshots replace a default of the same channel. */
export function adeV2Control(extra: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  const defaults: ControlSnapshot[] = [
    { channel: IPC.windowsEnsure, response: { mode: 'ade' } },
    { channel: IPC.codeWorkspaceListRepos, response: REPO_RECORDS },
    { channel: IPC.adeTaskBoard, response: adeFixture('board') },
    { channel: IPC.adeTaskChangeRequests, response: adeFixture('change-requests') },
    { channel: IPC.gitHostProviders, response: adeFixture('host-providers') },
    { channel: IPC.adeTaskWorkflows, response: adeFixture('workflows') },
    { channel: IPC.adeTaskRepos, response: adeFixture('repos') },
    { channel: IPC.adeTaskSetPlan },
    { channel: IPC.adeTaskShelveTask },
    { channel: IPC.adeTaskCaptureTask, response: adeFixture('task') },
    { channel: IPC.adeTaskUpdateTask, response: adeFixture('task') },
    { channel: IPC.adeTaskAddTaskRepo, response: adeFixture('branch') },
    { channel: IPC.adeTaskWorkflowYaml, response: adeFixture('workflow-yaml') },
    { channel: IPC.adeTaskValidateWorkflowYaml, response: adeFixture('workflow-validation') },
    { channel: IPC.adeTaskSaveWorkflow, response: firstWorkflow() },
    { channel: IPC.adeTaskSaveWorkflowYaml, response: firstWorkflow() },
    { channel: IPC.adeTaskImportWorkflow, response: firstWorkflow() },
    { channel: IPC.adeTaskNewWorkflow, response: firstWorkflow() },
    {
      channel: IPC.adeTaskStepYaml,
      response: contract('ade-step-library', 'AdeTaskService.StepYaml#implement'),
    },
    {
      channel: IPC.adeTaskValidateStepYaml,
      response: contract('ade-step-library', 'AdeTaskService.ValidateStepYaml#skip'),
    },
    { channel: IPC.adeTaskSaveStep, response: libraryStep() },
    { channel: IPC.adeTaskSaveStepYaml, response: libraryStep() },
    { channel: IPC.adeTaskNewStep, response: libraryStep() },
    { channel: IPC.adeTaskDeleteStep },
    { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/config/repos', files: [] } },
    {
      channel: IPC.repoConfigFile,
      response: contract('repo-config-file', 'RepoConfigService.SaveFile'),
    },
    {
      channel: IPC.repoConfigSaveFile,
      response: contract('repo-config-file', 'RepoConfigService.SaveFile'),
    },
    { channel: IPC.adeTaskAddFolder, response: adeFixture('folder-import') },
    {
      channel: IPC.adeTaskSetFolderWatch,
      response: adeFixture<{ folders: unknown[] }>('repos').folders[0],
    },
    { channel: IPC.adeTaskRemoveFolder },
    { channel: IPC.codeWorkspaceImportRepo, response: REPO_RECORDS[0] },
    { channel: IPC.adeTaskStartRun, response: adeFixture('start-run') },
    { channel: IPC.adeTaskSetTaskWorkflow, response: adeFixture('task') },
    { channel: IPC.adeTaskApprove },
    { channel: IPC.adeTaskRetryRun },
    { channel: IPC.adeTaskStepDone, response: adeFixture('task') },
    { channel: IPC.adeTaskSetTaskStep, response: adeFixture('task') },
    { channel: IPC.adeTaskHandovers, response: { handovers: [] } },
    { channel: IPC.adeTaskProofs, response: { proofs: [] } },
    { channel: IPC.adeTaskDbAudit, response: { entries: [] } },
    { channel: IPC.adeTaskUpdateHandover },
    { channel: IPC.adeTaskDismissHandover },
    { channel: IPC.adeTaskPanelForward, response: NO_PANEL_FORWARD },
    { channel: IPC.adeTaskForwardPanelEdits },
    { channel: IPC.adeTaskDismissPanelEdits },
    { channel: IPC.adeTaskArtifacts, response: { artifacts: [], gaps: [] } },
    { channel: IPC.adeTaskTrackedUpdates, response: { updates: [] } },
    { channel: IPC.adeTaskMarkTrackedSeen },
    { channel: IPC.adeTaskAddLink, response: { filed: 'stored', kind: 'link', artifact: null } },
    { channel: IPC.adeTaskEditLink, response: { filed: 'stored', kind: 'link', artifact: null } },
    { channel: IPC.adeTaskRemoveArtifact },
    { channel: IPC.adeTaskDismissFoundLink },
    { channel: IPC.adeTaskDetailsDiskChanges, response: [] },
    { channel: IPC.adeTaskDetailsAcceptDisk },
    { channel: IPC.adeTaskDetailsDiscardDisk },
    { channel: IPC.adeTaskDetailsFolder, response: { path: '/tmp/kira/tasks/t1' } },
    {
      channel: IPC.adeTaskSaveStatuses,
      response: (() => {
        const b = adeFixture<{ statuses: unknown[]; statusDefaults: unknown }>('board');
        return { statuses: b.statuses, defaults: b.statusDefaults };
      })(),
    },
    { channel: IPC.adeTaskRetrySetup },
    { channel: IPC.adeTaskReadLog, response: adeFixture('log-page') },
    { channel: IPC.adeTaskSessions, response: adeFixture('sessions') },
    { channel: IPC.adeTaskStopRun },
    { channel: IPC.adeTaskMarkSessionSeen, response: false },
    { channel: IPC.adeTaskTakeOver, response: adeFixture('launch') },
    { channel: IPC.adeTaskRestartSession, response: adeFixture('launch') },
    { channel: IPC.adeTaskCloseSession, response: null },
    { channel: IPC.adeTaskLaunchStep, response: adeFixture('launch') },
    { channel: IPC.adeTaskStartBranch, response: adeFixture('launch') },
    { channel: IPC.adeTaskStartAdHoc, response: adeFixture('launch') },
    { channel: IPC.adeTaskSend },
    { channel: IPC.adeTaskFocusSession, response: true },
    { channel: IPC.adeTaskArchiveRisk, response: adeFixture('archive-risk') },
    { channel: IPC.adeTaskRequiredServices, response: { items: [] } },
    { channel: IPC.adeTaskArchiveTask },
    { channel: IPC.adeTaskArchivedTask, response: archivedTaskFx() },
    { channel: IPC.adeTaskRestoreTask, response: adeFixture('task') },
    { channel: IPC.adeTaskRecordMerge },
    { channel: IPC.adeTaskSetQueuedAfter },
    { channel: IPC.adeTaskRebasePreview, response: REBASE_PREVIEW },
    { channel: IPC.adeTaskRebase, response: { runId: 'run-rebase', noOp: false } },
    { channel: IPC.adeTaskAbortRebase },
    { channel: IPC.adeTaskSetBranchBase },
    { channel: IPC.adeTaskSetTaskBranch, response: adeFixture('branch') },
    { channel: IPC.adeTaskUpdateTaskRepo, response: adeFixture('branch') },
    { channel: IPC.adeTaskRemoveTaskBranch },
    { channel: IPC.adeTaskRemoveTaskRepo },
    { channel: IPC.adeTaskRepoBranches, response: REPO_BRANCHES },
    { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  ];
  const overridden = new Set(extra.map((s) => s.channel));
  return [...defaults.filter((s) => !overridden.has(s.channel)), ...extra];
}

/** Opens the ade Plan on the fixture day; the clock is pinned before the first navigation. */
export async function openPlan(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  extra: readonly ControlSnapshot[] = [],
): Promise<KiraApp> {
  const app = await relaunch({ control: adeV2Control(extra), clockTime: FIXED_NOW });
  await app.window.locator('[data-testid="ade-plan"]').waitFor();
  return app;
}

/**
 * Hovers a card head so its action cluster shows (it is hidden until hover or focus), then waits
 * for `testid`, the cluster button the caller needs.
 */
export async function revealHead(page: Page, taskId: string, testid: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${taskId}"]`);
  await card.locator('[data-testid="ade-card-head"]').hover();
  await expect(card.locator(`[data-testid="${testid}"]`).first()).toBeVisible();
}

/**
 * Hovers a branch row (`board`: plan row, `panel`: task panel row) so its action cluster shows,
 * then waits for `testid`, the cluster button the caller needs.
 */
export async function revealRow(
  page: Page,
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

/**
 * Clicks the head of task `id` and waits until it is the selected card. The panel is always open
 * (the top task fills it before any click), so "panel visible" no longer proves the switch.
 */
export async function selectTask(page: Page, id: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${id}"]`);
  await card.locator('[data-testid="ade-card-head"]').click();
  await expect(card).toHaveAttribute('aria-current', 'true');
}

/** Opens the Sessions tab of task `taskId`'s panel. */
export async function openSessions(page: Page, taskId: string): Promise<void> {
  await selectTask(page, taskId);
  await page.locator('[data-testid="ade-panel-tab-sessions"]').click();
  await expect(page.locator('[data-testid="ade-sessions-tab"]')).toBeVisible();
}

export function bandOf(page: Page, day: number) {
  return page.locator(`[data-testid="ade-day-band"][data-ade-day="${day}"]`);
}

/** Pushes `runs` as an `ade:task:runs` event. */
export async function emitRuns(page: Page, runs: Record<string, unknown>[]): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskRunsChanged, { runs });
}

/** Pushes log `chunks` of one run or setup. */
export async function emitLog(
  page: Page,
  kind: 'run' | 'setup',
  id: string,
  chunks: { seq: number; at: number; stream: string; text: string }[],
): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskLogChanged, { kind, id, chunks });
}

/** Pushes an `ade:task:sessions` event; the renderer refetches the (static) sessions snapshot. */
export async function emitSessions(page: Page): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskSessionsChanged, null);
}

/** Pushes an `ade:task:open-session` event (the backend asking the window to show a session). */
export async function emitOpenSession(
  page: Page,
  event: { taskId: string; branchId: string; sessionId: string },
): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskOpenSession, event);
}

/** Pushes one Claude Code hook event for a terminal (`UserPromptSubmit`, `Stop`, `SessionEnd`, ...). */
export async function emitAgentEvent(
  page: Page,
  terminalId: string,
  event: string,
  cwd = '',
  extra: { agentId?: string; background?: number } = {},
): Promise<void> {
  await emitWailsEvent(page, IPC.agentEvent, {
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

/** Pushes the live agent-session list (one entry per Claude Code terminal). */
export async function emitAgentSessions(page: Page, terminalIds: readonly string[]): Promise<void> {
  await emitWailsEvent(page, IPC.agentSessions, {
    sessions: terminalIds.map((terminalId) => ({ terminalId, cwd: '' })),
  });
}

/** Opens the bill task's panel from its card. */
export async function openBillTask(page: Page): Promise<void> {
  await selectTask(page, 'T_bill');
  await page.locator('[data-testid="ade-panel"]').waitFor();
}

/** From any mode: opens the ADE Repositories page through the title-bar mode tab. */
export async function gotoAdeRepos(page: Page): Promise<void> {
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

/** A custom script record as `customScriptsList` returns it. */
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
  };
}

/** T_alerts moved to a not yet started Plan step of the standard workflow. */
export function alertsInPlan(b: AdeBoardFx): void {
  const alerts = b.tasks.find((x) => x.id === 'T_alerts');
  if (!alerts) throw new Error('fixture tasks missing');
  alerts.entryStepId = 'plan';
  alerts.workflowId = 'standard';
  alerts.runs = [];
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

/** Selects the card of `id` and waits for its Task tab. */
export async function openTask(page: Page, id: string): Promise<void> {
  await selectTask(page, id);
  await page.locator('[data-testid="ade-main-tab"]').waitFor();
}

/** Selects task `id` and opens its Details tab. */
export async function openDetails(page: Page, id = 'T_alerts'): Promise<void> {
  await openTask(page, id);
  await page.locator('[data-testid="ade-panel-tab-details"]').click();
  await expect(page.locator('[data-testid="ade-details-tab"]')).toBeVisible();
}

/** Opens the inspector's collapsed Advanced section. */
export const openAdvanced = async (page: Page): Promise<void> => {
  const toggle = page.locator('[data-testid="ade-wf-step-advanced"]');
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
};

/** Clicks Save and returns the args of the nth SaveWorkflow call. */
export async function saved<T>(
  page: Page,
  control: Parameters<typeof calls>[0],
  n: number,
): Promise<T> {
  await page.locator('[data-testid="ade-wf-save"]').click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveWorkflow)).toHaveLength(n);
  return calls(control, IPC.adeTaskSaveWorkflow)[n - 1]?.args as T;
}

/** The task whose single branch has a worktree: the Files window shows no branch picker. */
export const FILES_TASK = 'T_cart';
export const FILES_BRANCH = 'b_cart';

interface FileSearchFx {
  [path: string]: number[];
}

/** Mocks of the task Files window built from the ade-task-files contract (flows/adeflow
 *  TestTaskFiles): listing, the README read, search start, reveal, open and launchers. */
export function taskFilesControl(extra: readonly ControlSnapshot[] = []): ControlSnapshot[] {
  const defaults: ControlSnapshot[] = [
    { channel: IPC.adeTaskFiles, response: contract('ade-task-files', 'list') },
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
  const overridden = new Set(extra.map((s) => s.channel));
  return [...defaults.filter((s) => !overridden.has(s.channel)), ...extra];
}

/** The contract's search hits as one finished `kira:code:search` event. */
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

/**
 * Boots a task Files window for task `taskId`: the window's boot query answers the contract's
 * `window` target (flows/adeflow TestTaskFilesWindow) with that task. `control` replaces defaults.
 */
export async function openFilesWindow(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  control: readonly ControlSnapshot[] = taskFilesControl(),
  taskId = FILES_TASK,
): Promise<KiraApp> {
  const target = { ...contract<{ taskId: string }>('ade-task-files', 'window'), taskId };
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

/** Clicks the tree row of `path` in the open Files window and waits for the viewer to show it. */
export async function openTaskFile(page: Page, path: string): Promise<void> {
  await page.locator(`[data-testid="ade-files-row"][data-path="${path}"]`).click();
  await expect(page.locator(`[data-testid="ade-files-viewer"][data-path="${path}"]`)).toBeVisible();
}
