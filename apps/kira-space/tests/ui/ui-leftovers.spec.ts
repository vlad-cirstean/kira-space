import { DATA_OP } from '@shared/protocol/dataOps';
import { otherDriver } from '@workbench/testing/ui/driver/web';
import { emitPrompts, routed } from '@workbench/testing/ui/prompts';
import {
  controlSnapshots as redisControl,
  portSnapshots as redisPorts,
} from '../ipc/redis/redis.fixture';
import {
  apiTest,
  codicon,
  expect,
  holdWork,
  part,
  settle,
  studioTest,
  style,
  taskFilesWindowTest,
  test,
  type UiLocator,
  type UiPage,
  webEval,
} from './fixtures';
import { httpResponse, modeTab, savedHttpRequest } from './studio/support/apiMode';
import { collectionRow } from './studio/support/apiRows';
import { primaryChord } from './studio/support/chord';
import { installClipboardSpy, lastClipboardWrite } from './studio/support/clipboard';
import {
  connectAndExpand,
  connectionCreateArgs,
  createConnection,
  openConsoleFromMenu,
} from './studio/support/connect';
import { newConnectionControl } from './studio/support/connectionArgs';
import { acceptConfirm, cancelConfirm } from './studio/support/dialogs';
import { gridCell } from './studio/support/grid';
import {
  mongoConnectionSummary,
  WIDGETS_PATH,
  widgetsFixture,
} from './studio/support/mongoFixture';
import {
  COMPOSITE_PK_PATH,
  compositePkConnectAndOpen,
  postgresConnectionSummary,
} from './studio/support/postgresFixture';
import { openRedisBrowse, REDIS_DB0 } from './studio/support/redisFixture';
import { expandRow, findRow, openBrowseLeaf } from './studio/support/tree';
import {
  FIXED_NOW,
  openFilesWindow,
  openPlan,
  openTaskFile,
  selectTask,
  taskFilesControl,
} from './support/adeV2';
import { gitStreamParams } from './support/gitStreamMock';
import { BASE_RESULTS, PORT_CONTROL, PORT_REPO, SHA_A, SHA_B } from './support/gitUiPortFixtures';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent } from './support/mockRuntime';
import { OPEN } from './support/reviewWindow';
import type { ControlSnapshot } from './support/types';

// Unified primitives and behaviours in the ADE, the Repos panel and the status bar.

const t = (id: string) => `[data-testid="${id}"]`;
// --kira-search-match (25% warn), as either driver spells it.
const SEARCH_MATCH =
  /^(rgba\(213, 180, 73, 0\.25\d*\)|color\(srgb 0\.835\d* 0\.70\d* 0\.28\d* \/ 0\.25\))$/;

test('the notes toolbar toggles expose aria-pressed', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await selectTask(page, 'T_notif');
  await page.locator(t('ade-panel-tab-activity')).click();
  await page.locator(t('ade-note-add')).click();
  await page.locator(`${t('ade-note-composer')} ${part('rich-editor')}`).click();
  const bold = page.locator(t('ade-notes-toolbar-btn')).first();
  await expect(bold).toHaveAttribute('aria-pressed', 'false');
  await bold.click();
  await expect(bold).toHaveAttribute('aria-pressed', 'true');
});

test('the review code event opens the review; a window keydown does not', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [OPEN]);
  await selectTask(page, 'T_deps');
  // Where the menu accelerator is the keydown itself, only the platform's modifier opens. That
  // driver reads Meta as that modifier, so Cmd names the raw platform key.
  const native = otherDriver(page) !== undefined;
  const pressed = native ? 1 : 0;
  await page.keyboard.press('Control+Shift+R');
  await page.keyboard.press(native ? 'Cmd+Shift+R' : 'Meta+Shift+R');
  await expect.poll(() => calls(control, IPC.adeTaskOpenReviewWindow)).toHaveLength(pressed);

  await emitWailsEvent(page, IPC.reviewCode, null);
  await expect.poll(() => calls(control, IPC.adeTaskOpenReviewWindow)).toHaveLength(pressed + 1);
});

test('the Claude usage status item is one control-sm row high', async ({ relaunch }) => {
  const HOUR = 3_600_000;
  const snap = {
    state: 'ok',
    source: 'session',
    fiveHour: { usedPercent: 23, resetsAt: FIXED_NOW + 2 * HOUR },
    sevenDay: { usedPercent: 41, resetsAt: FIXED_NOW + 50 * HOUR },
    updatedAt: FIXED_NOW - 5 * 60_000,
  };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.agentUsageGet, response: snap },
  ]);
  const box = await page.locator(t('agent-usage-status')).boundingBox();
  expect(Math.round(box?.height ?? 0)).toBe(18);
});

test('an outside click keeps a dirty git credential dialog open', async ({ relaunch }) => {
  const { window } = await relaunch({
    control: [{ channel: IPC.gitCredentialProvide, response: true }],
  });
  const prompt = {
    requestId: 'req-1',
    source: 'ADE board',
    repoLabel: 'demo-repo',
    prompt: "Password for 'https://example.com':",
    masked: true,
  };
  await emitWailsEvent(window, IPC.gitCredential, [prompt]);
  await emitPrompts(window, [routed('git-credential', 'req-1')]);
  const dialog = window.locator(t('git-credential-dialog'));
  await expect(dialog).toBeVisible();

  await window.fill(t('git-credential-input'), 'hunter2');
  await window.mouse.click(2, 2);
  await expect(dialog).toBeVisible();
});

// Repos panel fixtures, as list-keyboard.spec.ts.
const REPO = {
  id: 'repo-1',
  name: 'demo-repo',
  root: '/tmp/demo-repo',
  repoId: '/tmp/demo-repo',
  sortOrder: 1,
  color: 'none',
  createdAt: '2026-01-01T00:00:00.000Z',
  hidden: false,
};
const README = [
  '# Top',
  '',
  '[jump](#bottom)',
  '',
  ...Array.from({ length: 80 }, (_, i) => `Paragraph ${i}\n`),
  '## Bottom',
  '',
  'The end.',
  '',
  // Trailing content lets the heading reach the pane top.
  ...Array.from({ length: 80 }, (_, i) => `Tail ${i}\n`),
].join('\n');

const REPO_CONTROL: ControlSnapshot[] = [{ channel: IPC.codeWorkspaceListRepos, response: [REPO] }];

test('F2 on a repo row starts the inline rename', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: REPO_CONTROL });
  const row = page.locator('[data-testid="repo-row"][data-repo-id="repo-1"]');
  await row.focus();
  await page.keyboard.press('F2');
  const input = page.locator(t('repo-rename-input'));
  await expect(input).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(input).toHaveCount(0);
});

taskFilesWindowTest(
  'a markdown heading link scrolls its target to the pane top',
  async ({ relaunch }) => {
    const { window: page } = await openFilesWindow(
      relaunch,
      taskFilesControl([
        {
          channel: IPC.adeTaskFileRead,
          response: {
            kind: 'found',
            text: README,
            bytes: README.length,
            limitBytes: 8 * 1024 * 1024,
            language: 'markdown',
            stat: { hash: 'h', size: README.length },
          },
        },
      ]),
    );
    await openTaskFile(page, 'README.md');
    await page.locator(t('ade-files-view-reading')).click();
    const pane = page.locator(t('ade-files-markdown'));
    await expect(pane).toBeVisible();
    const heading = pane.getByRole('heading', { name: 'Bottom' });
    await pane.getByRole('link', { name: 'jump' }).click();
    await expect
      .poll(async () => {
        const top = (await pane.boundingBox())?.y ?? 0;
        const at = (await heading.boundingBox())?.y ?? Number.POSITIVE_INFINITY;
        return Math.abs(at - top);
      })
      .toBeLessThan(48);
  },
);

test('a review diff that fails to load shows an Alert with Retry, and Retry reloads', async ({
  relaunch,
}) => {
  const branch = 'feature/example';
  const { window: page } = await relaunch({
    control: [
      ...PORT_CONTROL,
      {
        channel: IPC.tabsList,
        response: [
          {
            id: 'restored-review-diff',
            kind: 'repo-diff',
            connectionId: null,
            path: 'a.ts',
            order: 0,
            active: true,
            workspaceId: PORT_REPO.id,
            state: {
              left: SHA_B,
              right: SHA_A,
              leftLabel: 'main',
              rightLabel: branch,
              review: { branch, branchTip: SHA_A, leftLabel: 'main' },
            },
          },
        ],
      },
    ],
    gitStream: {
      repoId: PORT_REPO.repoId,
      extraResults: {
        ...BASE_RESULTS,
        'file.read': { kind: 'found', content: 'one\ntwo\nthree\n' },
        'review.snapshot': { kind: 'absent', text: null, reviewedAtSha: null },
        'review.resolveBase': {
          __sequence: [
            { __error: { code: 'E_INTERNAL', message: 'index.lock exists' } },
            {
              branch,
              base: 'main',
              reason: 'defaultBranch',
              range: { kind: 'ready', commitCount: 1 },
              candidates: [],
            },
          ],
        },
        'review.fileDiff': {
          path: 'a.ts',
          deltaSource: 'noSnapshot',
          body: { kind: 'text', hunks: [] },
          reviewedRanges: [],
          lineCount: 3,
          reviewedAtSha: null,
        },
        'review.comment.list': { at: SHA_A, comments: [] },
      },
      graphStreamChunks: [],
    },
  });
  const alert = page.locator('[data-slot="alert"]');
  await expect(alert).toBeVisible();
  const retry = alert.locator('[data-slot="button"]', { hasText: 'Retry' });
  await expect(retry).toBeVisible();
  expect(await gitStreamParams(page, 'review.resolveBase')).toHaveLength(1);

  await retry.click();
  await expect(alert).toHaveCount(0);
  expect((await gitStreamParams(page, 'review.resolveBase')).length).toBeGreaterThanOrEqual(2);
});

studioTest.describe('databases module', () => {
  const MENU = '[data-testid="context-menu"]';
  const CONFIRM = '[data-testid="confirm-dialog"]';
  const NOW = '2026-01-01T00:00:00.000Z';

  const GRID_ID = 'conn-ul-grid';
  const GRID_FIXTURE = compositePkConnectAndOpen(GRID_ID);
  const GRID_CONTROL: ControlSnapshot[] = [
    ...newConnectionControl(
      connectionCreateArgs('Leftover DB', 'green'),
      postgresConnectionSummary(GRID_ID, 'Leftover DB', 'green'),
    ),
    ...GRID_FIXTURE.control,
  ];

  async function openGridWithStagedEdit(page: UiPage): Promise<void> {
    await connectAndExpand(page, 'Leftover DB', 'green');
    await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
    await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
    await gridCell(page, 0, 'name').dblclick();
    await page.locator('[data-testid="grid-cell-input"]').fill('staged value');
    await page.keyboard.press('Enter');
    await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');
  }

  studioTest(
    'closing a data tab with a staged edit asks to discard; Cancel keeps the tab and the edit',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({ control: GRID_CONTROL, stream: GRID_FIXTURE.port });
      await openGridWithStagedEdit(page);

      await page
        .locator('[data-testid="tab"]')
        .first()
        .locator('[data-testid="tab-close"]')
        .click();
      await expect(page.locator(CONFIRM)).toBeVisible();
      await expect(page.locator('[data-testid="confirm-dialog-confirm"]')).toHaveText('Discard');
      await cancelConfirm(page);
      await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
      await expect(gridCell(page, 0, 'name')).toHaveAttribute('data-pending', 'true');

      await page
        .locator('[data-testid="tab"]')
        .first()
        .locator('[data-testid="tab-close"]')
        .click();
      await expect(page.locator('[data-testid="confirm-dialog-confirm"]')).toHaveText('Discard');
      await acceptConfirm(page);
      await expect(page.locator('[data-testid="tab"]')).toHaveCount(0);
    },
  );

  studioTest('Close others over a dirty tab asks once', async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: GRID_CONTROL, stream: GRID_FIXTURE.port });
    await openGridWithStagedEdit(page);
    await openConsoleFromMenu(page, '');
    await expect(page.locator('[data-testid="tab"]')).toHaveCount(2);

    await page.locator('[data-testid="tab"]').nth(1).click({ button: 'right' });
    await page.click('[data-testid="menu-item-close-others"]');
    await expect(page.locator('[data-testid="confirm-dialog-confirm"]')).toHaveText('Discard');
    await acceptConfirm(page);
    await expect(page.locator(CONFIRM)).toHaveCount(0);
    await expect(page.locator('[data-testid="tab"]')).toHaveCount(1);
  });

  async function openNewPostgresDialog(page: UiPage): Promise<void> {
    await page.click('[data-testid="add-connection"]');
    await expect(page.locator('[data-testid="new-connection-dialog"]')).toBeVisible();
    await page.click('[data-testid="connection-kind-postgres"]');
  }

  studioTest(
    'new connection dialog with a typed name: outside click keeps it open; Esc and X ask to discard; Discard closes',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({
        control: [{ channel: IPC.connectionsList, response: [] }],
      });
      const dialog = page.locator('[data-testid="new-connection-dialog"]');
      await openNewPostgresDialog(page);
      await page.fill('[data-testid="new-connection-name"]', 'Draft DB');

      await page.mouse.click(4, 4);
      await expect(dialog).toBeVisible();
      await expect(page.locator(CONFIRM)).toHaveCount(0);

      await page.keyboard.press('Escape');
      await expect(page.locator(CONFIRM)).toBeVisible();
      await expect(page.locator('[data-testid="confirm-dialog-confirm"]')).toHaveText('Discard');
      await cancelConfirm(page);
      await expect(dialog).toBeVisible();

      await page.click('[data-testid="new-connection-close"]');
      await expect(page.locator(CONFIRM)).toBeVisible();
      await cancelConfirm(page);
      await expect(dialog).toBeVisible();

      await page.click('[data-testid="new-connection-close"]');
      await page.click('[data-testid="confirm-dialog-confirm"]');
      await expect(dialog).toHaveCount(0);
      await expect(page.locator(CONFIRM)).toHaveCount(0);
    },
  );

  studioTest(
    'new connection dialog: Create stays off until the connection has a name',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({
        control: [{ channel: IPC.connectionsList, response: [] }],
      });
      await openNewPostgresDialog(page);

      const create = page.locator('[data-testid="new-connection-create"]');
      await expect(create).toBeDisabled();
      await page.fill('[data-testid="new-connection-name"]', 'Named DB');
      await expect(create).toBeEnabled();
      await page.fill('[data-testid="new-connection-name"]', '   ');
      await expect(create).toBeDisabled();
    },
  );

  studioTest(
    'creating a connection: Create is aria-busy while the create call is pending',
    async ({ relaunch }) => {
      const { window: page, control } = await relaunch({
        control: [
          { channel: IPC.connectionsList, response: [] },
          {
            channel: IPC.connectionsCreate,
            args: connectionCreateArgs('Busy DB'),
            response: postgresConnectionSummary('conn-ul-busy', 'Busy DB', 'green'),
            hold: true,
          },
        ],
      });
      await openNewPostgresDialog(page);
      await page.fill('[data-testid="new-connection-name"]', 'Busy DB');

      const create = page.locator('[data-testid="new-connection-create"]');
      await create.click();
      await expect(create).toHaveAttribute('aria-busy', 'true');
      control.release(IPC.connectionsCreate);
      await expect(page.locator('[data-testid="new-connection-dialog"]')).toHaveCount(0);
    },
  );

  const COLLECTION_TREE = {
    collections: [
      {
        id: 'col-1',
        name: 'Orders API',
        sortOrder: 0,
        createdAt: NOW,
        updatedAt: NOW,
        file: '/home/test/api/collection.json',
        environment: '',
      },
    ],
    items: [
      {
        id: 'item-health',
        collectionId: 'col-1',
        parentId: null,
        kind: 'request',
        name: 'Health check',
        sortOrder: 0,
        method: 'GET',
        url: 'https://api.example.com/healthz',
        createdAt: NOW,
        updatedAt: NOW,
        protocol: 'http',
      },
    ],
  };
  const HEALTH_REQUEST = savedHttpRequest('https://api.example.com/healthz');

  studioTest('Ctrl/Cmd+S in an HTTP request tab calls the save mock', async ({ relaunch }) => {
    const { window: page, control } = await relaunch({
      control: [
        { channel: IPC.collectionsList, response: COLLECTION_TREE },
        { channel: IPC.collectionsGetRequest, response: HEALTH_REQUEST },
        {
          channel: IPC.collectionsSaveRequest,
          response: COLLECTION_TREE.items[0],
        },
      ],
    });
    await modeTab(page, 'api').click();
    await collectionRow(page, 'col-1').locator('[data-testid="tree-twisty"]').click();
    await collectionRow(page, 'item-health').dblclick();
    await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

    await page.fill('[data-testid="http-url"]', 'https://api.example.com/healthz?x=1');
    await expect(page.locator('[data-testid="http-dirty"]')).toBeVisible();
    await page.locator('[data-testid="http-url"]').press(await primaryChord(page, 'S'));
    await expect(page.locator('[data-testid="http-dirty"]')).toHaveCount(0);
    expect(control.log().filter((e) => e.channel === IPC.collectionsSaveRequest)).toHaveLength(1);
  });

  const MONGO_ID = 'conn-ul-doc';
  const MONGO_FIXTURE = widgetsFixture(MONGO_ID);

  studioTest('Ctrl/Cmd+S in a document edit saves it', async ({ relaunch }) => {
    const { window: page, stream } = await relaunch({
      control: [
        { channel: IPC.connectionsList, response: [] },
        {
          channel: IPC.connectionsCreate,
          response: mongoConnectionSummary(MONGO_ID, 'Mongo UL', 'red'),
        },
        ...MONGO_FIXTURE.control,
      ],
      stream: MONGO_FIXTURE.port,
    });
    await createConnection(page, 'mongodb', 'Mongo UL');
    await expandRow(page, '');
    await expandRow(page, 'database:kira_test');
    await (await findRow(page, WIDGETS_PATH)).dblclick();
    await expect(page.locator('[data-testid="document-view"]')).toBeVisible();

    await page.locator('[data-testid="document-edit"]').first().click();
    await page.locator(part('editor-lines')).first().click();
    await page.keyboard.type(' ');
    await page.keyboard.press(await primaryChord(page, 'S'));
    await expect
      .poll(async () => (await stream.ops()).some((op) => op.op === DATA_OP.mutate))
      .toBe(true);
  });

  const REDIS_USER_NS = `${REDIS_DB0}/namespace:user`;
  const REDIS_USER1_NS = `${REDIS_USER_NS}/namespace:1`;
  const REDIS_BIGHASH = `${REDIS_USER1_NS}/key:user%3A1%3Abighash`;

  async function openBigHash(page: UiPage) {
    await openRedisBrowse(page);
    const browse = page.locator('[data-testid="browse-view"]');
    for (const ns of [REDIS_USER_NS, REDIS_USER1_NS]) {
      await browse.locator(`[data-testid="browse-row"][data-path="${ns}"]`).dblclick();
    }
    await openBrowseLeaf(page, REDIS_BIGHASH);
    const view = page.locator(`[data-testid="keyvalue-view"][data-path="${REDIS_BIGHASH}"]`);
    const rows = view.locator('[data-testid="keyvalue-row"]');
    await expect(rows.nth(2)).toBeVisible({ timeout: 15_000 });
    return { view, rows };
  }

  studioTest(
    'right-click on a KeyValue row selects it before the menu shows',
    { tag: '@web' },
    async ({ relaunch }) => {
      const { window: page } = await relaunch({ control: redisControl, stream: redisPorts });
      const { rows } = await openBigHash(page);

      // Records the row's aria-selected at the instant the menu node is inserted.
      await webEval(
        page,
        ({ menu }) => {
          const w = window as unknown as { __selectedAtMenu: string | null };
          w.__selectedAtMenu = null;
          new MutationObserver(() => {
            if (w.__selectedAtMenu !== null || !document.querySelector(menu)) return;
            w.__selectedAtMenu =
              document
                .querySelectorAll('[data-testid="keyvalue-row"]')[2]
                ?.getAttribute('aria-selected') ?? 'missing';
          }).observe(document.body, { childList: true, subtree: true });
        },
        { menu: MENU },
      );
      await rows.nth(2).click({ button: 'right' });
      await expect(page.locator(MENU)).toBeVisible();
      await expect(rows.nth(2)).toHaveAttribute('aria-selected', 'true');
      expect(
        await webEval(
          page,
          () => (window as unknown as { __selectedAtMenu: string }).__selectedAtMenu,
        ),
      ).toBe('true');
    },
  );

  studioTest(
    'a right click on a KeyValue row selects it as the menu shows @desktop',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({ control: redisControl, stream: redisPorts });
      const { rows } = await openBigHash(page);
      await expect(rows.nth(2)).not.toHaveAttribute('aria-selected', 'true');

      // The screen is drawn once per press, so the row and the menu show in one frame.
      await rows.nth(2).click({ button: 'right' });
      await expect(page.locator(MENU)).toBeVisible();
      await expect(rows.nth(2)).toHaveAttribute('aria-selected', 'true');
      await expect(rows.nth(1)).not.toHaveAttribute('aria-selected', 'true');
    },
  );

  studioTest('Browse: the tree.copyName chord copies the name', async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: redisControl, stream: redisPorts });
    await openRedisBrowse(page);
    const browse = page.locator('[data-testid="browse-view"]');
    await browse.locator(`[data-testid="browse-row"][data-path="${REDIS_USER_NS}"]`).dblclick();
    await browse.locator(`[data-testid="browse-row"][data-path="${REDIS_USER1_NS}"]`).dblclick();
    const keyRow = browse.locator(`[data-testid="browse-row"][data-path="${REDIS_BIGHASH}"]`);
    await expect(keyRow).toBeVisible();

    await installClipboardSpy(page);
    await keyRow.focus();
    await page.keyboard.press(await primaryChord(page, 'C'));
    await expect.poll(() => lastClipboardWrite(page)).toBe('user:1:bighash');
  });

  function httpRequestTab(state: Record<string, unknown>): Record<string, unknown> {
    return {
      id: 'tab-ul-1',
      connectionId: null,
      path: 'request',
      kind: 'http-request',
      order: 0,
      active: true,
      state: {
        ...savedHttpRequest('https://api.example.com/users'),
        itemId: null,
        name: '',
        requestPane: 'body',
        responsePane: 'body',
        responseView: 'pretty',
        requestPaneHeight: 0,
        ...state,
      },
      workspaceId: null,
    };
  }

  function httpResponseOf(body: string): Record<string, unknown> {
    return httpResponse({
      headers: [{ name: 'Content-Type', value: 'application/json' }],
      body,
      bodyBytes: body.length,
      elapsedMs: 10,
      finalUrl: 'https://api.example.com/users',
    });
  }

  apiTest(
    'pane InlineState: response formatting is hidden at 100 ms and visible within 1 s',
    async ({ relaunch }) => {
      const big = JSON.stringify({
        rows: Array.from({ length: 200_000 }, (_, i) => ({ id: i, v: 'x' })),
      });
      const { window: page } = await relaunch({
        control: [
          { channel: IPC.tabsList, response: [httpRequestTab({})] },
          { channel: IPC.httpSend, response: httpResponseOf(big) },
        ],
      });
      await holdWork(page);
      await page.click('[data-testid="http-send"]');
      const pending = page.locator('[data-testid="http-response-formatting"]');
      // Behavior under test: the formatting indicator shows only after a delay.
      await settle(page, 'the indicator is still held back by its show delay', 100);
      await expect(pending).toHaveCount(0);
      await expect(pending).toBeVisible({ timeout: 1_000 });
    },
  );

  apiTest(
    'response find bar: count text, Enter and Shift+Enter move the current match',
    async ({ relaunch }) => {
      const body = '{"id":1,"name":"Ada","note":"Ada Lovelace"}';
      const { window: page } = await relaunch({
        control: [
          { channel: IPC.tabsList, response: [httpRequestTab({})] },
          { channel: IPC.httpSend, response: httpResponseOf(body) },
        ],
      });
      await page.click('[data-testid="http-send"]');
      await expect(page.locator('[data-testid="http-status"]')).toContainText('200');
      await page.click('[data-testid="http-find-toggle"]');
      await page.fill('[data-testid="http-find-input"]', 'Ada');
      const count = page.locator('[data-testid="http-find-count"]');
      await expect(count).toHaveText('Match 1 of 2');

      await page.locator('[data-testid="http-find-input"]').press('Enter');
      await expect(count).toHaveText('Match 2 of 2');
      await expect(page.locator(part('editor-find-current'))).toHaveCount(1);
      await page.locator('[data-testid="http-find-input"]').press('Shift+Enter');
      await expect(count).toHaveText('Match 1 of 2');
      await expect(page.locator(part('editor-find-current'))).toHaveCount(1);
    },
  );

  studioTest('project tree search renders matches as highlighted marks', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [
        {
          channel: IPC.connectionsList,
          response: [
            postgresConnectionSummary('conn-ul-1', 'Alpha DB', 'blue'),
            postgresConnectionSummary('conn-ul-2', 'Bravo DB', 'cyan'),
          ],
        },
      ],
    });
    await page.click('[data-testid="toggle-search"]');
    await page.fill('[data-testid="tree-search"]', 'Alpha');
    const mark = page.locator(`[data-slot="highlighted-text"] ${part('text-mark')}`).first();
    await expect(mark).toHaveText('Alpha');
    await expect(mark).toHaveCSS('background-color', SEARCH_MATCH);
  });

  studioTest('collections tree expansion survives a reload', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.collectionsList, response: COLLECTION_TREE }],
    });
    await modeTab(page, 'api').click();
    await collectionRow(page, 'col-1').locator('[data-testid="tree-twisty"]').click();
    await expect(collectionRow(page, 'item-health')).toBeVisible();

    await page.reload();
    await modeTab(page, 'api').click();
    await expect(collectionRow(page, 'item-health')).toBeVisible();
  });

  studioTest(
    'a tooltip layer sits above TextPromptDialog',
    { tag: '@web' },
    async ({ relaunch }) => {
      const { window: page } = await relaunch({
        control: [...GRID_CONTROL, { channel: IPC.queriesList, response: [] }],
        stream: GRID_FIXTURE.port,
      });
      await connectAndExpand(page, 'Leftover DB', 'green');
      await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
      await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();
      await page.click('[data-testid="filter-history-button"]');
      await page.click('[data-testid="save-current-filter"]');
      const prompt = page.locator('[data-testid="text-prompt"]');
      await expect(prompt).toBeVisible();

      const [promptZ, tooltipZ] = await webEval(page, () => {
        const scrim = document.querySelector('[data-testid="text-prompt"]') as HTMLElement;
        const probe = document.createElement('div');
        probe.style.cssText = 'position:fixed;z-index:var(--kira-z-tooltip)';
        document.body.appendChild(probe);
        const z = getComputedStyle(probe).zIndex;
        probe.remove();
        return [getComputedStyle(scrim).zIndex, z];
      });
      expect(Number(tooltipZ)).toBeGreaterThan(Number(promptZ));
    },
  );

  studioTest(
    'tree rows and toolbar buttons use the default cursor; a link button uses pointer',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({
        control: [
          {
            channel: IPC.connectionsList,
            response: [postgresConnectionSummary('conn-ul-1', 'Alpha DB', 'blue')],
          },
          { channel: IPC.tabsList, response: [httpRequestTab({ requestPane: 'settings' })] },
        ],
      });
      const cursor = (loc: UiLocator) => style(loc, 'cursor');
      await modeTab(page, 'studio').click();
      await expect
        .poll(() => cursor(page.locator('[data-testid="tree-row"]').first()))
        .toBe('default');
      await expect
        .poll(() => cursor(page.locator('[data-testid="add-connection"]')))
        .toBe('default');

      await modeTab(page, 'api').click();
      await page.click('[data-testid="http-request-pane-settings"]');
      await expect
        .poll(() => cursor(page.locator('[data-testid="http-settings-edit-global"]')))
        .toBe('pointer');
    },
  );

  studioTest(
    'filter history: pin toggles the row without reopening the menu',
    async ({ relaunch }) => {
      const SAVED = {
        id: 'q-1',
        connectionId: GRID_ID,
        path: COMPOSITE_PK_PATH,
        name: 'Small ids',
        kind: 'filter',
        pinned: false,
        body: { where: 'id <= 5', orderBy: '' },
        createdAt: NOW,
        usedAt: null,
      };
      const { window: page, control } = await relaunch({
        control: [
          ...GRID_CONTROL,
          { channel: IPC.queriesList, response: [SAVED] },
          { channel: IPC.queriesUpdate, response: { ...SAVED, pinned: true } },
        ],
        stream: GRID_FIXTURE.port,
      });
      await connectAndExpand(page, 'Leftover DB', 'green');
      await (await findRow(page, COMPOSITE_PK_PATH)).dblclick();
      await expect(page.locator('[data-testid="data-grid"]')).toBeVisible();

      await page.click('[data-testid="filter-history-button"]');
      const panel = page.locator('[data-testid="filter-history"]');
      await expect(panel).toBeVisible();
      const pin = panel
        .locator('[data-testid="saved-entry"] [data-testid="saved-entry-pin"]')
        .first();
      // --kira-fg-subtle, the unpinned star.
      await expect(pin.locator(codicon('star-empty'))).toHaveCSS('color', 'rgb(142, 142, 151)');

      await pin.click();
      await expect
        .poll(() => control.log().filter((e) => e.channel === IPC.queriesUpdate))
        .toHaveLength(1);
      expect(control.log().find((e) => e.channel === IPC.queriesUpdate)?.args).toEqual({
        id: 'q-1',
        name: null,
        pinned: true,
        expect: { name: 'Small ids', pinned: false },
      });
      await expect(panel).toBeVisible();
    },
  );
});
