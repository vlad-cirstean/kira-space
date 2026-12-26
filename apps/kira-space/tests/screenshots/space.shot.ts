import { CAPTURE_LAUNCH, CAPTURE_NOW } from '@workbench/testing/screenshots/capture';
import { part } from '@workbench/testing/ui/driver/parts';
import { blurFocused } from '@workbench/testing/ui/driver/web';
import { buildPackedChunk } from '@workbench/testing/ui/packedChunk';
import { expect, test } from '../ui/fixtures';
import { adeV2Control, FIXED_NOW } from '../ui/support/adeV2';
import { buildGraphStreamChunk } from '../ui/support/graphStreamFixture';
import { IPC } from '../ui/support/ipcChannels';
import { restoredRepoTabs } from '../ui/support/repoFiles';
import { repoRowById } from '../ui/support/repoRows';
import type { ControlSnapshot } from '../ui/support/types';
import {
  graphMockResults,
  graphParents,
  graphTab,
  graphViewState,
} from '../visual/support/gitGraph';
import { shoot } from './support/shoot';

// Presentation screenshots of Kira Space from the production bundle against the mocked runtime;
// `bun run screenshots`.

test.beforeAll(() => {
  expect(CAPTURE_NOW).toBe(FIXED_NOW);
});

const REPO = {
  id: 'repo-acme-web',
  name: 'acme-web',
  root: '/Users/ana/code/acme-web',
  repoId: '/Users/ana/code/acme-web',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};

// Deterministic hex that reads like a real hash, not a repeated byte.
const sha = (n: number) =>
  Array.from({ length: 5 }, (_, i) =>
    ((Math.imul(n + 1, 2654435761) + Math.imul(i + 1, 40503)) >>> 0).toString(16).padStart(8, '0'),
  ).join('');
const COMMIT_SECONDS = Math.floor(CAPTURE_NOW / 1000) - 3.5 * 3600;
const IDENTITY = {
  name: 'Alice Morgan',
  email: 'alice.morgan@acme.example',
  timestamp: COMMIT_SECONDS,
};

const SUBJECTS = [
  "Merge branch 'feature/search' into main",
  'Add search box to the toolbar',
  'Fix off-by-one in order paging',
  'Refactor the cart store',
  'Add column resize handles to the orders table',
  'Document the keyboard shortcuts',
  'Release 1.4.0',
  'Tighten the checkout lane colours',
  'Add the order detail pane',
  'Initial commit',
];

const rows = SUBJECTS.map((subject, n) => ({
  sha: sha(n),
  subject,
  parents: graphParents(sha, n),
  decoration:
    n === 0
      ? [
          { kind: 'branch' as const, name: 'main', isHead: true },
          { kind: 'remoteBranch' as const, name: 'origin/main' },
        ]
      : n === 1
        ? [{ kind: 'branch' as const, name: 'feature/search', isHead: false }]
        : n === 6
          ? [{ kind: 'tag' as const, name: 'v1.4.0' }]
          : [],
}));

const MOCK_RESULTS = graphMockResults({
  repo: REPO,
  identity: IDENTITY,
  subjects: SUBJECTS,
  rows,
  sha,
  tag: 'v1.4.0',
  body: 'Adds a search box to the toolbar with case, word and regex toggles.\n\nThe order list filters as you type.',
  trailers: [],
});

const VIEW_STATE = graphViewState(
  REPO.repoId,
  rows.length,
  { author: 110, date: 80, graph: 60 },
  320,
);

test('space git graph', async ({ relaunch, consoleErrors }) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
    { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/config/repos', files: [] } },
    { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
    {
      channel: IPC.codeWorkspaceRepoHeads,
      args: { ids: [REPO.id] },
      response: [{ id: REPO.id, head: { kind: 'branch', name: 'main' } }],
    },
    {
      channel: IPC.tabsList,
      response: [graphTab('acme-web-graph', REPO.id, VIEW_STATE)],
    },
  ];
  const { window: win } = await relaunch({
    ...CAPTURE_LAUNCH,
    control,
    gitStream: {
      repoId: REPO.repoId,
      extraResults: MOCK_RESULTS,
      graphStreamChunks: [
        buildGraphStreamChunk(
          REPO.repoId,
          0,
          buildPackedChunk(rows, {
            timestamp: IDENTITY.timestamp,
            dictionary: [IDENTITY.name, IDENTITY.email],
          }),
        ),
      ],
    },
  });
  const grid = win.locator('[data-testid="commit-grid"]');
  await expect(grid.locator(`${part('grid-row')}[data-row="9"]`)).toBeVisible();
  await expect(grid).toContainText(SUBJECTS[1] as string);
  await grid.locator(`${part('grid-row')}[data-row="1"]`).click();
  const detail = win.locator('[data-testid="detail-region"]');
  await expect(detail).toBeVisible();
  await expect(detail.locator('[data-testid="file-tree-row"]').first()).toBeVisible();

  await shoot(win, 'space-git-graph', consoleErrors);
  await shoot(win, 'space-commit-detail', consoleErrors);
});

const PAGING_SOURCE = [
  'export interface Page<T> {',
  '  rows: T[];',
  '  offset: number;',
  '  hasMore: boolean;',
  '}',
  '',
  '/** Slices one page of `rows`, clamping the offset into range. */',
  'export function pageOf<T>(rows: readonly T[], offset: number, size: number): Page<T> {',
  '  const start = Math.min(Math.max(offset, 0), rows.length);',
  '  const end = Math.min(start + size, rows.length);',
  '  return { rows: rows.slice(start, end), offset: start, hasMore: end < rows.length };',
  '}',
  '',
  'export function pageCount(total: number, size: number): number {',
  '  return Math.max(1, Math.ceil(total / size));',
  '}',
  '',
].join('\n');

test('space workspace', async ({ relaunch, consoleErrors }) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
    { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/config/repos', files: [] } },
    { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
    { channel: IPC.adeTaskSessions, response: { sessions: [] } },
    {
      channel: IPC.codeWorkspaceRepoHeads,
      args: { ids: [REPO.id] },
      response: [{ id: REPO.id, head: { kind: 'branch', name: 'main' } }],
    },
    restoredRepoTabs(REPO.id, [{ kind: 'repo-file', path: 'src/lib/paging.ts', active: true }]),
    {
      channel: IPC.codeWorkspaceReadFile,
      args: { id: REPO.id, path: 'src/lib/paging.ts' },
      response: {
        kind: 'found',
        text: PAGING_SOURCE,
        bytes: PAGING_SOURCE.length,
        limitBytes: 8 * 1024 * 1024,
        language: 'typescript',
      },
    },
  ];
  const { window: win } = await relaunch({
    ...CAPTURE_LAUNCH,
    control,
    gitStream: {
      repoId: REPO.repoId,
      extraResults: MOCK_RESULTS,
      graphStreamChunks: [
        buildGraphStreamChunk(
          REPO.repoId,
          0,
          buildPackedChunk(rows, {
            timestamp: IDENTITY.timestamp,
            dictionary: [IDENTITY.name, IDENTITY.email],
          }),
        ),
      ],
    },
  });
  await repoRowById(win, REPO.id).click();
  const editor = win.locator(part('editor')).first();
  await expect(editor).toContainText('pageCount');
  await blurFocused(win);
  await expect(win.locator(part('editor')).first()).not.toBeFocused();

  await shoot(win, 'space-workspace', consoleErrors);
});

test('space agents board', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({ ...CAPTURE_LAUNCH, control: adeV2Control() });
  await win.locator('[data-testid="ade-plan"]').waitFor();
  await expect(win.locator('[data-testid="ade-task"]').first()).toBeVisible();

  await shoot(win, 'space-agents-board', consoleErrors);
});

const RUN_STAMP = '2026-09-01T09:00:00.000Z';
const RUN_SCHEDULE = {
  cron: '0 9 * * 1-5',
  timezone: 'UTC',
  enabled: true,
  confirm: false,
  timeout: '30m',
  params: {},
  taskId: '',
  branchId: '',
};
const runScript = (
  id: string,
  name: string,
  order: number,
  extra: Record<string, unknown> = {},
) => ({
  id,
  kind: 'script',
  name,
  command: 'make build',
  params: [],
  smart: null,
  schedule: null,
  workingDir: '',
  dirMode: 'kira',
  useAdeDir: false,
  environment: '',
  mcp: null,
  savedSecrets: [],
  color: 'none',
  collection: '',
  sortOrder: order,
  createdAt: RUN_STAMP,
  updatedAt: RUN_STAMP,
  ...extra,
});
const RUN_SCRIPTS = [
  runScript('nightly', 'Nightly build', 0, {
    command: 'make build && make test',
    color: 'blue',
    schedule: { ...RUN_SCHEDULE, cron: '0 2 * * *' },
  }),
  runScript('triage', 'Triage new issues', 1, {
    kind: 'smart',
    command: 'Read the new issues and label each by area.',
    color: 'green',
    smart: {
      model: 'sonnet',
      maxBudgetUsd: 1,
      noCostCap: false,
      timeout: '15m',
      tools: ['Read', 'Grep', 'Glob'],
      bashPatterns: [],
      mcp: [],
    },
    schedule: RUN_SCHEDULE,
  }),
  runScript('lint', 'Lint all', 2, { command: 'bun run lint' }),
  runScript('seed', 'Seed demo data', 3, { command: './scripts/seed.sh' }),
];

const HOUR = 3_600_000;
const scriptRun = (
  id: string,
  script: (typeof RUN_SCRIPTS)[number],
  hoursAgo: number,
  state: 'done' | 'failed',
  reason: string,
) => ({
  id,
  scriptId: script.id,
  scriptName: script.name,
  color: script.color,
  kind: script.kind,
  trigger: script.schedule ? 'scheduled' : 'terminal',
  state,
  terminalId: '',
  cwd: `/kira/automations/${script.id}`,
  command: script.kind === 'smart' ? '' : script.command,
  outcome: {
    status: state,
    reason,
    source: 'exit',
    reported: false,
    exitCode: state === 'done' ? 0 : 1,
    outputTail: '',
  },
  createdAt: CAPTURE_NOW - hoursAgo * HOUR,
  startedAt: CAPTURE_NOW - hoursAgo * HOUR,
  finishedAt: CAPTURE_NOW - hoursAgo * HOUR + 41_000,
  model: '',
  sessionId: '',
  prompt: '',
  provider: '',
  resumable: false,
  resumedFrom: '',
  params: [],
  tools: { tools: [], allowedTools: [], mcpServers: [] },
  taskId: '',
  taskTitle: '',
  branchId: '',
  branchLabel: '',
});
const [NIGHTLY, TRIAGE, LINT] = RUN_SCRIPTS as [
  (typeof RUN_SCRIPTS)[number],
  (typeof RUN_SCRIPTS)[number],
  (typeof RUN_SCRIPTS)[number],
];
const RUNS = [
  scriptRun('run-1', NIGHTLY, 7, 'done', 'finished'),
  scriptRun('run-2', TRIAGE, 5, 'done', 'finished'),
  scriptRun('run-3', LINT, 26, 'failed', 'exited with status 1'),
  scriptRun('run-4', NIGHTLY, 31, 'done', 'finished'),
  scriptRun('run-5', TRIAGE, 29, 'done', 'finished'),
];

test('space runs', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: [
      { channel: IPC.windowsEnsure, response: { mode: 'git' } },
      { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/config/repos', files: [] } },
      { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
      { channel: IPC.adeTaskSessions, response: { sessions: [] } },
      {
        channel: IPC.customScriptsList,
        response: {
          dir: '~/.kira-space/runs',
          collections: [],
          scripts: RUN_SCRIPTS,
          problems: [],
          secretStorage: {
            available: true,
            backend: 'keychain',
            insecureFallback: false,
            reason: null,
          },
        },
      },
      { channel: IPC.scriptRunsList, response: RUNS },
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      { channel: IPC.scriptRunsNextFires, response: [CAPTURE_NOW + 3 * HOUR] },
      {
        channel: IPC.scriptRunsResolveDir,
        response: {
          path: '/kira/automations/triage',
          mode: 'kira',
          base: '/kira',
          blocker: '',
          branch: '',
          pending: false,
        },
      },
      {
        channel: IPC.scriptRunsReadLog,
        response: {
          chunks: [
            {
              text: 'Reading 6 new issues\r\nLabelled #412 as area/checkout\r\nLabelled #413 as area/search\r\nDone.\r\n',
            },
          ],
          truncated: false,
        },
      },
    ],
  });
  await win.locator('[data-testid="mode-tab"][data-mode="automations"]').click();
  await expect(win.locator('[data-testid="automations-panel"]')).toBeVisible();
  await expect(win.locator('[data-testid="script-triage"]')).toBeVisible();
  await win.locator('[data-testid="script-triage"]').click();
  await win.locator('[data-testid="toggle-operations-panel"]').click();
  await expect(win.locator('[data-op-id="run:run-2"]')).toBeVisible();

  await shoot(win, 'space-runs', consoleErrors);
});
