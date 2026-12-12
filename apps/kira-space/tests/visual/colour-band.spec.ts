import type { Locator, Page } from '@playwright/test';
import type { ApprovalItem } from '@shared/domain/approvals';
import { liveItem, pushApprovals } from '@workbench/testing/ui/approvals';
import type { ControlSnapshot } from '../ipc/support/types';
import { expect, reviewTest, studioTest, taskFilesWindowTest, test } from '../ui/fixtures';
import { modeTab, savedHttpRequest } from '../ui/studio/support/apiMode';
import { openVariablesTab } from '../ui/studio/support/apiRows';
import { connectionCreateArgs, createConnection } from '../ui/studio/support/connect';
import {
  APP_PATH,
  ORDER_ITEMS_PATH,
  orderItemsFixture,
  postgresConnectionSummary,
} from '../ui/studio/support/postgresFixture';
import { openProofWindow, SESSION_ID, session } from '../ui/studio/support/proof';
import { connectionRow, expandRow, findRow } from '../ui/studio/support/tree';
import { openWindow } from '../ui/support/adeReviewStep';
import {
  adeFixture,
  adeV2Control,
  FILES_TASK,
  openFilesWindow,
  openPlan,
  openTask,
} from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { dbOp } from '../ui/support/dbOps';
import { installGitStreamMock } from '../ui/support/gitStreamMock';
import { IPC } from '../ui/support/ipcChannels';
import { restoredRepoTabs } from '../ui/support/repoFiles';
import { settleFonts } from './studio/support/settle';

// Colour band visuals: one element-scoped shot per surface that paints an owner's band, at
// deviceScaleFactor 2.

test.use({ deviceScaleFactor: 2 });

const t = (id: string) => `[data-testid="${id}"]`;
const NOW = '2026-01-01T00:00:00Z';

async function shot(page: Page, target: Locator, name: string): Promise<void> {
  await settleFonts(page);
  await page.mouse.move(2, 2);
  await expect(target).toHaveScreenshot(`${name}.png`);
}

const SKY = postgresConnectionSummary('conn-band', 'Orders DB', 'sky');
const AMBER = { ...postgresConnectionSummary('conn-amber', 'Reports DB', 'amber'), sortOrder: 1 };
const FIXTURE = orderItemsFixture('conn-band');

studioTest('studio: tree groups, data head and tabs', async ({ relaunch }) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.connectionsList, response: [AMBER] },
    { channel: IPC.connectionsCreate, args: connectionCreateArgs('Orders DB'), response: SKY },
    ...FIXTURE.control,
  ];
  const { window: page } = await relaunch({ control, stream: FIXTURE.port });
  await page.setViewportSize({ width: 1400, height: 900 });
  await createConnection(page, 'postgres', 'Orders DB');
  const conn = connectionRow(page, 'Orders DB');
  await expect(conn).toBeVisible();
  await conn.click({ button: 'right' });
  await page.click(t('menu-item-connect'));
  await expect(conn.locator('.status-dot')).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await conn.locator(t('tree-twisty')).click();
  await expandRow(page, 'database:kira_test');
  await expandRow(page, 'database:kira_test/schema:app');
  const row = await findRow(page, ORDER_ITEMS_PATH);
  await row.dblclick();
  await expect(page.locator(t('data-grid'))).toBeVisible();

  const tree = page.locator(t('tree-background'));
  await shot(page, tree, 'studio-tree');
  await shot(page, page.locator(t('view-head')).first(), 'studio-data-head');
  await (await findRow(page, `${APP_PATH}/table:orders`)).dblclick();
  const strip = page.locator(t('tab-strip-wrapper'));
  const tabs = page.locator(t('tab'));
  await expect(tabs).toHaveCount(2);
  await shot(page, strip, 'studio-tabs');
  await tabs.first().hover();
  await settleFonts(page);
  await expect(strip).toHaveScreenshot('studio-tabs-hover.png');
  await tabs.first().click({ modifiers: ['Control'] });
  await shot(page, strip, 'studio-tabs-multi-selected');
  await (await findRow(page, `${APP_PATH}/table:orders`)).hover();
  await settleFonts(page);
  await expect(tree).toHaveScreenshot('studio-tree-hover.png');
});

const COL = 'col-1';
const STAGING = 'env-staging';
const LOCAL = 'env-local';
const bandRow = (
  scope: string,
  ownerId: string,
  name: string,
  over: Record<string, unknown> = {},
) => ({
  id: `${ownerId}-${name}`,
  scope,
  ownerId,
  name,
  value: '',
  isSecret: false,
  secretSet: false,
  sortOrder: 0,
  description: '',
  ...over,
});
const bandEnv = (id: string, name: string, order: number, isActive: boolean, color: string) => ({
  id,
  name,
  sortOrder: order,
  isActive,
  color,
  description: '',
  file: `${name.toLowerCase()}.environment.yaml`,
});
const ITEM = {
  id: 'item-1',
  collectionId: COL,
  parentId: null,
  kind: 'request',
  name: 'List orders',
  sortOrder: 0,
  method: 'GET',
  url: 'https://{{base_url}}/orders?page={{page_size}}&key={{missing_key}}',
  createdAt: NOW,
  updatedAt: NOW,
};
const API: ControlSnapshot[] = [
  {
    channel: IPC.collectionsList,
    response: {
      collections: [
        {
          id: COL,
          name: 'Orders API',
          file: 'orders-api.collection.yaml',
          sortOrder: 0,
          createdAt: NOW,
          updatedAt: NOW,
        },
      ],
      items: [ITEM],
    },
  },
  {
    channel: IPC.collectionsGetRequest,
    response: savedHttpRequest(ITEM.url),
  },
  {
    channel: IPC.variablesListEnvironments,
    response: [
      bandEnv(STAGING, 'Staging', 0, true, 'green'),
      bandEnv(LOCAL, 'Local', 1, false, 'violet'),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'collection', ownerId: COL },
    response: [
      bandRow('collection', COL, 'base_url', { value: 'api.example.com', description: 'API root' }),
      bandRow('collection', COL, 'page_size', { value: '20' }),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'environment', ownerId: STAGING },
    response: [
      bandRow('environment', STAGING, 'base_url', { value: 'staging.example.com' }),
      bandRow('environment', STAGING, 'token', { isSecret: true, secretSet: true }),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'environment', ownerId: LOCAL },
    response: [
      bandRow('environment', LOCAL, 'base_url', { value: 'localhost:8080' }),
      bandRow('environment', LOCAL, 'token', { isSecret: true }),
    ],
  },
];

studioTest('api: http head, environment select, request variables', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: API });
  await page.setViewportSize({ width: 1400, height: 900 });
  await modeTab(page, 'api').click();
  await page
    .locator(`[data-testid="collection-row"][data-id="${COL}"]`)
    .locator(t('tree-twisty'))
    .click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  const head = page.locator(t('http-request-view')).locator(t('view-head'));
  await expect(head).toBeVisible();
  await shot(page, head, 'api-http-head');
  await shot(page, page.locator(t('api-environment-select')), 'api-environment-select');
  await page.click(t('http-unresolved-chip'));
  await expect(page.locator(t('request-var-missing_key'))).toBeVisible();
  await settleFonts(page);
  await expect(page.locator(t('request-variables'))).toHaveScreenshot('api-request-variables.png');
});

studioTest('api: variables view heads and matrix', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: API });
  await page.setViewportSize({ width: 1400, height: 700 });
  await modeTab(page, 'api').click();
  await openVariablesTab(page);
  await expect(page.locator(t('matrix-row-token'))).toBeVisible();
  const view = page.locator(t('variables-matrix'));
  await shot(page, view, 'api-variables-matrix');
  // Narrow: one column with an environment owner picker, the head takes the environment band.
  await page.setViewportSize({ width: 900, height: 600 });
  await expect(page.locator(t('matrix-env-picker'))).toBeVisible();
  await shot(page, view, 'api-variables-narrow-env-owner');
  await page.click(t('matrix-env-picker'));
  await page.locator(t('matrix-env-option')).filter({ hasText: 'Orders API' }).click();
  await shot(page, view, 'api-variables-narrow-collection-owner');
});

studioTest('approvals: header band and target chip', async ({ relaunch }) => {
  const items = contract<ApprovalItem[]>('approvals-studio', 'ApprovalsService.List').map(
    (item, i) => liveItem(item, 600, Date.now() + i),
  );
  const { window: page } = await relaunch({ control: [] });
  await page.setViewportSize({ width: 1400, height: 900 });
  await pushApprovals(page, items);
  const dialog = page.locator(t('approvals-dialog'));
  await expect(dialog).toBeVisible();
  await expect(page.locator(t('db-mcp-approval-statement')).first()).toBeVisible();
  await settleFonts(page);
  await page.mouse.move(2, 2);
  await expect(dialog.locator('[data-slot="dialog-header"]')).toHaveScreenshot(
    'approvals-header.png',
    {
      mask: [page.locator(t('approval-countdown'))],
    },
  );
  await expect(dialog.locator(t('approval-target')).first()).toHaveScreenshot(
    'approvals-target.png',
  );
  await expect(dialog).toHaveScreenshot('approvals-dialog.png', {
    mask: [page.locator(t('approval-countdown'))],
  });
});

const card = (id: string) => `[data-testid="ade-card"][data-task-id="${id}"]`;
const cardHead = (id: string) => `${card(id)} ${t('ade-card-head')}`;

test('ade: plan board, branch chips and tip', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1400, height: 2400 });
  await page.locator(t('ade-load-all')).click();
  await page.locator(cardHead('T_search')).click();
  await page.locator(cardHead('T_auth')).hover();
  await settleFonts(page);
  await expect(page.locator(t('ade-plan'))).toHaveScreenshot('ade-plan-board.png');
  await page.mouse.move(2, 2);
  await expect(page.locator(card('T_search'))).toHaveScreenshot('ade-plan-card-repo-chips.png');
  await page
    .locator(`${t('ade-branch-row')}[data-branch-id="b_auth"] ${t('ade-branch-name')}`)
    .hover();
  await expect(page.locator(t('ade-branch-tip'))).toBeVisible();
  await settleFonts(page);
  await expect(page.locator(t('ade-branch-tip'))).toHaveScreenshot('ade-branch-tip.png');
});

test('ade: later shelf rows, details head and status editor', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.locator(t('ade-tab-later')).click();
  await page.locator(t('ade-later')).waitFor();
  await settleFonts(page);
  await page.mouse.move(2, 2);
  await expect(page.locator(t('ade-later'))).toHaveScreenshot('ade-later-shelf.png');
  await page
    .locator(t('ade-tab-plan'))
    .click()
    .catch(() => undefined);
  await page.locator(t('ade-tab-workflows')).click();
  await page.locator(t('ade-workflows')).waitFor();
  await page.locator(t('ade-wf-tab-statuses')).click();
  await expect(page.locator(t('ade-status-list'))).toBeVisible();
  await shot(page, page.locator(t('ade-status-list')), 'ade-status-editor-list');
});

test('ade: needs rows and all-sessions group heads', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1400, height: 1200 });
  await page.locator(t('ade-tab-needs')).click();
  await expect(page.locator(t('ade-needs-item'))).toHaveCount(4);
  await shot(page, page.locator(t('ade-needs-item')).first().locator('xpath=..'), 'ade-needs-rows');
  await page.locator(t('ade-needs-all')).click();
  await expect(page.locator(t('ade-all-session'))).toHaveCount(13);
  await shot(page, page.locator(t('ade-all-sessions')), 'ade-all-sessions-groups');
});

test('ade: task details head and status menu', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await page.setViewportSize({ width: 1400, height: 900 });
  await openTask(page, 'T_alerts');
  await shot(page, page.locator(t('ade-panel-head')), 'ade-details-head');
  await page.mouse.move(2, 2);
  await page.locator(card('T_alerts')).click({ button: 'right', position: { x: 60, y: 30 } });
  await page.locator(t('menu-item-ade-task-status')).click();
  await expect(page.locator(t('menu-item-ade-task-status-in-review'))).toBeVisible();
  await settleFonts(page);
  await expect(page.locator('[data-slot="dropdown-menu-sub-content"]').last()).toHaveScreenshot(
    'ade-status-menu.png',
  );
});

test('ade: repos page rows and head', async ({ relaunch }) => {
  const record = (id: string, name: string, order: number, color: string, hidden = false) => ({
    id,
    name,
    root: `/tmp/${name}`,
    repoId: `/tmp/${name}`,
    sortOrder: order,
    color,
    createdAt: NOW,
    hidden,
  });
  const repos = [
    record('repo-web-app', 'acme-customer-dashboard-web-frontend', 1, 'violet'),
    record('repo-api', 'acme-platform-core-api-service', 2, 'amber', true),
    record('repo-docs', 'acme-docs', 3, 'green'),
    record('repo-none', 'acme-scratch', 4, 'none'),
  ];
  const { window: win } = await relaunch({
    control: adeV2Control([
      { channel: IPC.windowsEnsure, response: { mode: 'ade' } },
      { channel: IPC.codeWorkspaceListRepos, response: repos },
    ]),
  });
  await win.setViewportSize({ width: 1400, height: 820 });
  await win.locator(t('ade-tab-repos')).click();
  const page = win.locator(t('ade-repos'));
  await expect(page.locator(t('ade-repos-repo-head'))).toBeVisible();
  await shot(win, page, 'ade-repos-page');
});

test('ade: add link target repo chip', async ({ relaunch }) => {
  const target = contract<Record<string, unknown>>(
    'ade-host-link',
    'AdeTaskService.ResolveHostLink#pr',
  );
  const args = contract<{ url: string }>('ade-host-link', 'args:AdeTaskService.ResolveHostLink');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskCandidateBranches, response: adeFixture('candidates') },
    {
      channel: IPC.adeTaskReadLinkText,
      response: contract('branch-picker', 'AdeTaskService.ReadLinkText#changeRequest'),
    },
    { channel: IPC.adeTaskResolveHostLink, response: target },
  ]);
  await page.setViewportSize({ width: 1400, height: 900 });
  await page.locator(t('ade-add')).click();
  await page.locator(t('ade-add-tab-branch')).click();
  await page.locator(t('ade-branch-search')).fill(args.url);
  await expect(page.locator(t('ade-link-target'))).toBeVisible();
  await shot(page, page.locator(t('ade-link-target')), 'ade-link-target');
});

reviewTest('ade: review window title bar with repo chip', async ({ relaunch }) => {
  const { page } = await openWindow(relaunch, 'answered');
  await page.setViewportSize({ width: 1400, height: 900 });
  await expect(page.locator(t('ade-task-band'))).toBeVisible();
  await shot(page, page.locator(t('ade-task-band')), 'ade-review-bar');
});

taskFilesWindowTest('ade: files window title band', async ({ relaunch }) => {
  const { window: page } = await openFilesWindow(relaunch);
  await page.setViewportSize({ width: 1400, height: 900 });
  await expect(page.locator(t('ade-task-band'))).toBeVisible();
  await shot(page, page.locator(t('ade-task-band')), 'files-window-title-band');
});

studioTest('proof: window title band', async ({ relaunch, uiServer }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.proofWindowTarget, response: { sessionId: SESSION_ID } },
      { channel: IPC.proofSession, response: { ...session(), taskId: FILES_TASK } },
      { channel: IPC.adeTaskBoard, response: adeFixture('board') },
    ],
  });
  await page.setViewportSize({ width: 1400, height: 900 });
  await openProofWindow(page, uiServer.url);
  await expect(page.locator(t('ade-task-band'))).toBeVisible();
  await shot(page, page.locator(t('ade-task-band')), 'proof-window-title-band');
});

studioTest('operations: connection chips', async ({ relaunch }) => {
  const conns = [
    postgresConnectionSummary('conn-ops-1', 'Warehouse DB', 'blue'),
    postgresConnectionSummary('conn-ops-2', 'Reports DB', 'amber'),
    postgresConnectionSummary('conn-ops-3', 'Scratch DB', 'none'),
  ];
  const op = (id: string, connectionId: string, command: string) =>
    dbOp({
      id,
      connectionId,
      tabId: null,
      startedAt: NOW,
      durationMs: 12,
      kind: 'read',
      status: 'ok',
      rows: 3,
      command,
      error: null,
      source: 'user',
    });
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: conns },
      {
        channel: IPC.opsRecent,
        response: [
          op('op-a', 'conn-ops-1', 'select * from orders'),
          op('op-b', 'conn-ops-2', 'select count(*) from events'),
          op('op-c', 'conn-ops-3', 'select 1'),
        ],
      },
    ],
  });
  await page.setViewportSize({ width: 1400, height: 800 });
  await page.click(t('toggle-operations-panel'));
  await expect(page.locator(t('op-row'))).toHaveCount(3);
  await shot(page, page.locator(t('operations-panel')), 'operations-connection-chips');
});

const REPO = (id: string, name: string, order: number, color: string) => ({
  id,
  name,
  root: `/tmp/${name}`,
  repoId: `/tmp/${name}`,
  sortOrder: order,
  color,
  createdAt: NOW,
});
const GIT_REPOS = [
  REPO('repo-a', 'acme-web', 1, 'violet'),
  REPO('repo-b', 'acme-api', 2, 'amber'),
  REPO('repo-c', 'acme-docs', 3, 'none'),
];
const WORKTREES = {
  worktrees: [
    ['/tmp/acme-web', 'refs/heads/main', true],
    ['/tmp/acme-web-feature', 'refs/heads/feature', false],
  ].map(([path, branch, isMain], i) => ({
    path,
    head: String(i).repeat(40),
    branch,
    isBare: false,
    isDetached: false,
    isMain,
    isCurrent: isMain,
    locked: null,
    prunable: null,
    openElsewhere: false,
  })),
};

test('git: repo and worktree rows, repo tabs', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: GIT_REPOS },
      restoredRepoTabs('repo-a', [
        { kind: 'repo-file', path: 'a.ts' },
        { kind: 'repo-file', path: 'b.ts' },
      ]),
    ],
  });
  await installGitStreamMock(page, '/tmp/acme-web', {
    'repo.open': undefined,
    'worktree.list': WORKTREES,
  });
  await page.setViewportSize({ width: 1400, height: 800 });
  const rowA = page.locator('[data-testid="repo-row"][data-repo-id="repo-a"]');
  await expect(rowA).toBeVisible();
  await rowA.locator(t('repo-row-expand')).click();
  await expect(page.locator(t('repo-worktree-row')).first()).toBeVisible();
  await shot(page, rowA.locator('xpath=ancestor::*[@role="listbox"][1]'), 'git-repo-rows');
  const strip = page.locator(t('tab-strip-wrapper'));
  if (await strip.isVisible()) await shot(page, strip, 'git-repo-tabs');
});

test('automations: script rows and script run tabs', async ({ relaunch }) => {
  const script = (id: string, name: string, color: string, order: number) => ({
    id,
    kind: 'script',
    name,
    command: 'npm run dev',
    color,
    params: [],
    smart: null,
    workingDir: '',
    dirMode: 'kira',
    useAdeDir: false,
    collection: '',
    sortOrder: order,
    createdAt: NOW,
    updatedAt: NOW,
  });
  const scripts = [
    script('s-a', 'Dev server', 'sky', 0),
    script('s-b', 'Lint', 'amber', 1),
    script('s-c', 'Seed', 'none', 2),
  ];
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [] },
      { channel: IPC.customScriptsList, response: { collections: [], scripts } },
    ],
  });
  await page.setViewportSize({ width: 1400, height: 800 });
  await modeTab(page, 'automations').click();
  await expect(page.locator(t('script-s-a'))).toBeVisible();
  await page.locator(t('script-s-a')).click();
  await shot(page, page.locator(t('script-s-a')).locator('xpath=..'), 'automations-script-rows');
});
