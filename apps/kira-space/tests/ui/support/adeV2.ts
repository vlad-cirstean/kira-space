import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, type Locator, type Page } from '@playwright/test';
import type { ContractJson } from '@workbench/testing/ui/contract';
import type { KiraApp, RelaunchOptions } from '../fixtures';
import { contract } from './contract';
import { calls } from './ipcCalls';
import { IPC } from './ipcChannels';
import { emitWailsEvent } from './mockRuntime';
import type { ControlSnapshot } from './types';

// Fixtures are captures anchored to `FIXED_NOW` (Tue 2026-09-22).
export const FIXED_NOW = 1_790_070_000_000;

const FIXTURE_DIR = resolve(__dirname, '../../fixtures/ade-v2');

export function adeFixture<T = unknown>(name: string): T {
  return JSON.parse(readFileSync(resolve(FIXTURE_DIR, `${name}.json`), 'utf8')) as T;
}

export function rgbOf(hex: string): string {
  const [r, g, b] = [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));
  return `rgb(${r}, ${g}, ${b})`;
}

const TOKENS = readFileSync(
  resolve(__dirname, '../../../../../packages/theme/src/tokens.css'),
  'utf8',
);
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

export function statusInk(name: string): string {
  const m = TOKENS.match(new RegExp(`--kira-task-status-${name}:\\s*(#[0-9a-f]{6});`));
  if (!m?.[1]) throw new Error(`status colour ${name} missing`);
  return rgbOf(m[1]);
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

function libraryStep(): unknown {
  return contract('ade-step-library', 'AdeTaskService.SaveStep#ok');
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
    { channel: IPC.adeTaskWorkflowYaml, response: adeFixture('workflow-yaml') },
    { channel: IPC.adeTaskValidateWorkflowYaml, response: adeFixture('workflow-validation') },
    { channel: IPC.adeTaskSaveWorkflow, response: firstWorkflow() },
    { channel: IPC.adeTaskSaveWorkflowYaml, response: firstWorkflow() },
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
    {
      channel: IPC.adeTaskTimeline,
      response: {
        events: [],
        steps: [],
        stepsText: '',
        current: '',
        statusId: '',
        needsYou: false,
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
    { channel: IPC.adeTaskBeginMerge },
    { channel: IPC.adeTaskEndMerge },
    { channel: IPC.adeTaskSetQueuedAfter },
    { channel: IPC.adeTaskRebasePreview, response: REBASE_PREVIEW },
    { channel: IPC.adeTaskAskOrchestrator, response: { delivered: false, noOp: false } },
    { channel: IPC.adeTaskAbortRebase },
    { channel: IPC.adeTaskSetBranchBase },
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

export async function revealHead(page: Page, taskId: string, testid: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${taskId}"]`);
  await card.locator('[data-testid="ade-card-head"]').hover();
  await expect(card.locator(`[data-testid="${testid}"]`).first()).toBeVisible();
}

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

export async function selectTask(page: Page, id: string): Promise<void> {
  const card = page.locator(`[data-testid="ade-card"][data-task-id="${id}"]`);
  await card.locator('[data-testid="ade-card-head"]').click();
  await expect(card).toHaveAttribute('aria-current', 'true');
}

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

export async function emitLog(
  page: Page,
  kind: 'run' | 'setup',
  id: string,
  chunks: { seq: number; at: number; stream: string; text: string }[],
): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskLogChanged, { kind, id, chunks });
}

export async function emitSessions(page: Page): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskSessionsChanged, null);
}

export async function emitOpenSession(
  page: Page,
  event: { taskId: string; branchId: string; sessionId: string },
): Promise<void> {
  await emitWailsEvent(page, IPC.adeTaskOpenSession, event);
}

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

export async function emitAgentSessions(page: Page, terminalIds: readonly string[]): Promise<void> {
  await emitWailsEvent(page, IPC.agentSessions, {
    sessions: terminalIds.map((terminalId) => ({ terminalId, cwd: '' })),
  });
}

export async function openBillTask(page: Page): Promise<void> {
  await selectTask(page, 'T_bill');
  await page.locator('[data-testid="ade-panel"]').waitFor();
}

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

/** A channel in `extra` replaces every default snapshot of that channel. */
function withOverrides(
  defaults: readonly ControlSnapshot[],
  extra: readonly ControlSnapshot[],
): ControlSnapshot[] {
  const overridden = new Set(extra.map((s) => s.channel));
  return [...defaults.filter((s) => !overridden.has(s.channel)), ...extra];
}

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

export async function openTask(page: Page, id: string): Promise<void> {
  await selectTask(page, id);
  await page.locator('[data-testid="ade-main-tab"]').waitFor();
}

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

export interface LibraryFx {
  workflows: { workflow: { steps: { id: string }[] } | null }[];
  [key: string]: unknown;
}

/**
 * Workflows answer whose Steps tab lists one library step per id, each a copy of the step with
 * that id in the fixture workflows (file `<id>.yaml`).
 */
export function libraryListing(
  ids: readonly string[],
  base: LibraryFx = adeFixture<LibraryFx>('workflows'),
): ControlSnapshot {
  const all = base.workflows.flatMap((w) => w.workflow?.steps ?? []);
  const steps = ids.map((id) => {
    const step = all.find((s) => s.id === id);
    if (!step) throw new Error(`no fixture step ${id}`);
    return {
      fileName: `${id}.yaml`,
      path: `~/.kira-space/config/steps/${id}.yaml`,
      step: { ...step, use: '' },
      error: null,
      usedBy: [],
      hash: `hash-${id}.yaml`,
    };
  });
  return { channel: IPC.adeTaskWorkflows, response: { ...base, steps } };
}

/** Opens the Steps tab; the first library step is selected. */
export async function openLibraryStep(
  relaunch: Parameters<typeof openPlan>[0],
  ids: readonly string[],
  extra: readonly ControlSnapshot[] = [],
  base?: LibraryFx,
) {
  const app = await openPlan(relaunch, [libraryListing(ids, base), ...extra]);
  await app.window.locator('[data-testid="ade-tab-workflows"]').click();
  await app.window.locator('[data-testid="ade-wf-tab-steps"]').click();
  await app.window.locator('[data-testid="ade-step-form"]').waitFor();
  return app;
}

/** Selects the library step with this id. */
export async function pickLibraryStep(page: Page, id: string): Promise<void> {
  await page.locator(`[data-testid="ade-step-row"][data-file="${id}.yaml"]`).click();
  await expect(page.locator('[data-testid="ade-wf-step"]')).toHaveAttribute('data-step-id', id);
}

/** Clicks Save and returns the nth SaveStep call's arguments. */
export async function savedStep<T>(
  page: Page,
  control: Parameters<typeof calls>[0],
  n: number,
): Promise<{ fileName: string; baseHash: string; step: T }> {
  await page.locator('[data-testid="ade-wf-save"]').click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveStep)).toHaveLength(n);
  return calls(control, IPC.adeTaskSaveStep)[n - 1]?.args as {
    fileName: string;
    baseHash: string;
    step: T;
  };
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

export async function openTaskFile(page: Page, path: string): Promise<void> {
  await page.locator(`[data-testid="ade-files-row"][data-path="${path}"]`).click();
  await expect(page.locator(`[data-testid="ade-files-viewer"][data-path="${path}"]`)).toBeVisible();
}

const setupId = (id: string) => `[data-testid="${id}"]`;

export const logPage = (kind: 'run' | 'setup', id: string, lines: string[], stream: string) => ({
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

export async function openSetup(page: Page): Promise<void> {
  await page.locator('[data-testid="ade-branch-row"][data-branch-id="b_searchui"]').first().click();
  await expect(page.locator(setupId('ade-worktree-setup'))).toBeVisible();
}

/** Opens the plan with branch b_searchui in setup `state` and `lines` as its setup log. */
export async function openSetupLog(
  relaunch: (options?: RelaunchOptions) => Promise<KiraApp>,
  state: 'running' | 'ready',
  lines: string[],
): Promise<Locator> {
  const board = adeBoard((b) => {
    const row = b.branches.find((x) => x.id === 'b_searchui');
    if (row) row.setup = { state, startedAt: 1790067000000 };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskReadLog, response: setupLog(lines, 'stdout') },
  ]);
  await openSetup(page);
  return page.locator(setupId('ade-worktree-setup')).locator(setupId('ade-run-log'));
}

/** Turns the Details Timeline toggle on; it persists per device, so click only when off. */
export async function showDetailsTimeline(page: Page): Promise<void> {
  const toggle = page.locator('[data-testid="ade-details-timeline-toggle"]');
  if ((await toggle.getAttribute('aria-pressed')) !== 'true') await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
}
