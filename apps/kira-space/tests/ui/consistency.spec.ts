import { defaultLayout } from '@shared/domain/layout';
import { installDockerMocks } from '../../../../packages/docker-ui/src/testing/ui/dockerMock';
import {
  codicon,
  expect,
  part,
  studioTest,
  style,
  test,
  type UiLocator,
  type UiPage,
} from './fixtures';
import { modeTab, openHttpModeAndNewRequest } from './studio/support/apiMode';
import { PG_CONN } from './studio/support/copyScenarios';
import { openExecPane, settingsWith } from './studio/support/execPane';
import { openSettings } from './studio/support/settings';
import { connectionRow } from './studio/support/tree';
import {
  adeFixture,
  adeV2Control,
  FIXED_NOW,
  openAdeRepos,
  openPlan,
  selectTask,
} from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { emitWailsEvent, waitForWailsListener } from './support/mockRuntime';
import { restoredRepoTabs } from './support/repoFiles';
import type { ControlSnapshot } from './support/types';

// The Space consistency pass. Backend halves: adeflow TestStaleWorkflowSaveReportsCatalogText,
// appflow layout_test.go.

interface BoardFx {
  tasks: { id: string; est: string }[];
}

const t = (id: string) => `[data-testid="${id}"]`;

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

const HIDDEN_REPO = { ...REPO, id: 'repo-hidden', name: 'hidden-repo', hidden: true };

const DIFF_SNAP: ControlSnapshot = {
  channel: IPC.codeWorkspaceReadDiff,
  args: { id: REPO.id, path: 'c.ts' },
  response: {
    path: 'c.ts',
    language: 'typescript',
    head: { kind: 'found', text: 'export const c = 1;\n', bytes: 20, limitBytes: 8 * 1024 * 1024 },
    worktree: {
      kind: 'found',
      text: 'export const c = 2;\n',
      bytes: 20,
      limitBytes: 8 * 1024 * 1024,
    },
  },
};

test('the menu command palette event lists Stop all and the two API-only commands in API mode', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.collectionsList, response: { collections: [], items: [] } }],
  });
  await page.locator('[data-testid="mode-tab"][data-mode="api"]').click();
  await emitWailsEvent(page, IPC.commandPalette, undefined);
  await expect(page.locator(t('command-palette-input'))).toBeVisible();
  const items = page.locator(t('command-palette-item'));
  await expect(items).toHaveCount(3);
  await expect
    .poll(async () =>
      Promise.all((await items.all()).map((e) => e.getAttribute('data-command-id'))),
    )
    .toEqual(['work.stopAll', 'api.dynamicValues', 'api.importCurl']);
});

test('the command palette lists only Stop all outside API mode', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await page.locator('[data-testid="mode-tab"][data-mode="git"]').click();
  await emitWailsEvent(page, IPC.commandPalette, undefined);
  const items = page.locator(t('command-palette-item'));
  await expect(items).toHaveCount(1);
  await expect(items).toHaveAttribute('data-command-id', 'work.stopAll');
});

test('the menu find event focuses the open diff find widget', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.codeWorkspaceListRepos, response: [REPO] },
      DIFF_SNAP,
      restoredRepoTabs(REPO.id, [{ kind: 'repo-diff', path: 'c.ts', active: true }]),
    ],
    gitStream: { repoId: REPO.repoId, extraResults: { 'repo.open': null } },
  });
  await page.locator(`${t('repo-row')}[data-repo-id="${REPO.id}"]`).click();
  await expect(page.locator(t('repo-diff-editor'))).toBeVisible();
  await expect(page.locator(`${part('diff-editor')} ${part('editor')}`).first()).toBeVisible();
  await page
    .locator(`${part('diff-editor')} ${part('editor')}`)
    .first()
    .click();
  await waitForWailsListener(page, IPC.viewFind);
  await emitWailsEvent(page, IPC.viewFind, undefined);
  await expect(page.locator(`${part('editor')} ${part('find-widget-open')}`).first()).toBeVisible();
});

test('the ADE panel width comes back from the stored layout', async ({ relaunch }) => {
  const layout = { ...defaultLayout, panel: { ...defaultLayout.panel, ade: { width: 520 } } };
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.layoutGetAll, response: layout },
  ]);
  await selectTask(page, 'T_bill');
  await expect(page.locator(t('ade-panel-resize-handle'))).toHaveAttribute('aria-valuenow', '520');
});

test('Appearance shows the font family field', async ({ relaunch }) => {
  const { window: page } = await relaunch();
  await emitWailsEvent(page, IPC.openSettings, undefined);
  await page.locator(t('settings-section-Appearance')).click();
  await expect(page.locator(t('settings-font-family'))).toBeVisible();
  await expect(page.locator(t('font-preview'))).toBeVisible();
});

test('the Git front door and the ADE no-repos view render module-start', async ({ relaunch }) => {
  const git = await relaunch({
    control: [{ channel: IPC.windowsEnsure, response: { mode: 'git' } }],
  });
  await expect(git.window.locator(`${t('git-start')}[data-slot="module-start"]`)).toBeVisible();
  const ade = await relaunch({
    control: adeV2Control([
      { channel: IPC.windowsEnsure, response: { mode: 'ade' } },
      { channel: IPC.codeWorkspaceListRepos, response: [] },
    ]),
  });
  await expect(ade.window.locator(`${t('ade-view')} [data-slot="module-start"]`)).toBeVisible();
});

test('the Git panel empty state has no button', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.codeWorkspaceListRepos, response: [HIDDEN_REPO] }],
  });
  const empty = page.locator(t('repos-all-hidden'));
  await expect(empty).toHaveAttribute('data-slot', 'empty-state');
  await expect(empty.getByRole('button', { includeHidden: true })).toHaveCount(0);
});

test('the estimate unit is a secondary tabs control', async ({ relaunch }) => {
  const board = adeFixture<BoardFx>('board');
  const target = board.tasks.find((x) => x.id === 'T_notif');
  if (target) target.est = '';
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await selectTask(page, 'T_notif');
  await expect(
    page.locator(t('ade-panel')).locator('[data-slot="secondary-tabs"]', {
      has: page.locator(t('ade-estimate-unit-d')),
    }),
  ).toBeVisible();
});

test('a repo colour swatch tooltip names the colour', async ({ relaunch }) => {
  const { window: page } = await openAdeRepos(relaunch);
  await page.locator(`${t('repo-color')} ${t('color-blue')}`).hover({ force: true });
  await expect(page.locator('[data-slot="tooltip-content"]')).toContainText('Blue');
});

test('day band labels use the locale weekday names', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const tomorrow = new Date(FIXED_NOW + 24 * 60 * 60 * 1000);
  const weekday = new Intl.DateTimeFormat('en', { weekday: 'short', timeZone: 'UTC' }).format(
    tomorrow,
  );
  await expect(
    page.locator(`${t('ade-day-band')}[data-ade-day="1"] ${t('ade-band-label')}`),
  ).toContainText(`${weekday} ${tomorrow.getUTCDate()}`);
});

// The load-error icon's colour: the muted one, not the error tone.
const MUTED_ICON = 'rgb(142, 142, 151)';

studioTest.describe('databases module', () => {
  // UI half of the consistency audit; Go half: internal/flows/appflow/errors_test.go.

  const BRIDGE_PKG = 'github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge';

  const DOCKER_OK = {
    state: 'ok',
    endpoint: {
      context: 'default',
      host: 'unix:///var/run/docker.sock',
      source: 'default',
      secure: true,
      remote: false,
    },
    engine: {
      version: '29.0.0',
      apiVersion: '1.52',
      os: 'linux',
      arch: 'amd64',
      operatingSystem: 'Debian',
      kernelVersion: '6.1',
      cpus: 8,
      memTotal: 16 * 1024 ** 3,
      containers: 0,
      running: 0,
      paused: 0,
      stopped: 0,
      images: 1,
    },
  };

  type Relaunch = Parameters<Parameters<typeof test>[2]>[0]['relaunch'];

  async function openDockerWith(
    relaunch: Relaunch,
    handlers: Record<string, (args: unknown) => unknown>,
    control: readonly ControlSnapshot[] = [],
  ): Promise<UiPage> {
    const { window: page } = await relaunch({ control });
    await installDockerMocks(page, {
      bridgePkg: BRIDGE_PKG,
      handlers: { Status: () => DOCKER_OK, ...handlers },
    });
    await modeTab(page, 'docker').click();
    await expect(page.locator('[data-testid="docker-panel"]')).toBeVisible();
    return page;
  }

  const dockerError = (code: string, message: string) => () => ({ error: { code, message } });

  studioTest('QueryState: E_NOT_FOUND offers no Retry, E_INTERNAL does', async ({ relaunch }) => {
    const notFound = await openDockerWith(relaunch, {
      Containers: dockerError('E_NOT_FOUND', 'gone'),
    });
    const panel = notFound.locator('[data-testid="docker-panel"]');
    await expect(panel.locator('[data-testid="query-error"]')).toBeVisible();
    await expect(panel.locator('[data-testid="query-retry"]')).toHaveCount(0);
  });

  studioTest('QueryState: E_INTERNAL offers Retry', async ({ relaunch }) => {
    const page = await openDockerWith(relaunch, {
      Containers: dockerError('E_INTERNAL', 'database is locked'),
    });
    const panel = page.locator('[data-testid="docker-panel"]');
    await expect(panel.locator('[data-testid="query-error"]')).toContainText('database is locked');
    await expect(panel.locator('[data-testid="query-retry"]')).toHaveText('Retry');
    const failure = panel.locator('[data-testid="query-error"]');
    await expect(failure.locator(`[data-slot="empty-icon"] ${codicon()}`)).toHaveCSS(
      'width',
      '24px',
    );
    await expect(failure.locator(`${part('error-tone')}`)).toHaveCount(0);
    const icon = failure.locator(`[data-slot="empty-icon"] ${codicon()}`);
    await expect.poll(() => style(icon, 'color')).toBe(MUTED_ICON);
  });

  studioTest(
    'QueryState: E_CONTRACT renders the fixed Kira sentence around the detail',
    async ({ relaunch }) => {
      const page = await openDockerWith(relaunch, {
        Containers: dockerError('E_CONTRACT', 'id is required'),
      });
      await expect(
        page.locator('[data-testid="docker-panel"] [data-testid="query-error"]'),
      ).toContainText('Something went wrong inside Kira (id is required).');
    },
  );

  studioTest(
    'QueryState: the loading spinner stays hidden at 100 ms and shows within 1 s',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({ control: [] });
      const docker = await installDockerMocks(page, {
        bridgePkg: BRIDGE_PKG,
        handlers: {
          Status: () => DOCKER_OK,
          Containers: () => new Promise<never>(() => undefined),
        },
      });
      await page.clock.install();
      await page.clock.pauseAt(new Date(Date.now() + 1000));
      await modeTab(page, 'docker').click();

      const loading = page.locator('[data-testid="docker-panel"] [data-testid="query-loading"]');
      let elapsed = 0;
      await expect
        .poll(async () => {
          await page.clock.runFor(10);
          elapsed += 10;
          return docker.calls('Containers').length;
        })
        .toBeGreaterThan(0);
      expect(elapsed).toBeLessThan(100);
      await expect(loading).toBeHidden();
      await page.clock.runFor(1000);
      await expect(loading).toBeVisible();
    },
  );

  studioTest(
    'reduced motion: dialogs skip animation, the loading Spinner keeps animate-spin',
    { tag: '@web' },
    async ({ relaunch }) => {
      const { window: page } = await relaunch({ control: [] });
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await openSettings(page);

      const duration = await style(
        page.locator('[data-testid="settings-dialog"]'),
        'animation-duration',
      );
      const raw = duration.split(',')[0].trim();
      const ms = raw.endsWith('ms') ? Number.parseFloat(raw) : Number.parseFloat(raw) * 1000;
      expect(ms).toBeLessThanOrEqual(0.01);
      await page.keyboard.press('Escape');

      await installDockerMocks(page, {
        bridgePkg: BRIDGE_PKG,
        handlers: {
          Status: () => DOCKER_OK,
          Containers: () => new Promise<never>(() => undefined),
        },
      });
      await modeTab(page, 'docker').click();
      await expect(
        page.locator(
          `[data-testid="docker-panel"] [data-testid="query-loading"] ${codicon()}${part('spinning')}`,
        ),
      ).toBeVisible();
    },
  );

  studioTest(
    'LinkService.OpenExternal rejection is announced in the live region',
    async ({ relaunch }) => {
      const { window: page } = await relaunch({
        control: [
          settingsWith({}),
          {
            channel: IPC.dbMcpExecTools,
            response: contract<{ tools: unknown[] }>('dbmcp-exec', 'cliMissing'),
          },
          { channel: IPC.linkOpenExternal, error: { code: 'E_INTERNAL', message: 'no handler' } },
        ],
      });
      await openExecPane(page);
      await page.locator('[data-testid="settings-exec-tool-docs-kubectl"]').click();

      await expect(page.locator('[data-testid="app-live-region"]')).toHaveText(
        'Couldn’t open the link',
      );
    },
  );

  studioTest('first-run and api-start render the module front door', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.connectionsList, response: [] }],
    });
    await expect(page.locator('[data-testid="first-run"][data-slot="module-start"]')).toBeVisible();

    await modeTab(page, 'api').click();
    await expect(page.locator('[data-testid="api-start"][data-slot="module-start"]')).toBeVisible();
  });

  studioTest('side-panel empties are EmptyState with no button', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.connectionsList, response: [] }],
    });
    const connections = page.locator('[data-testid="project-panel"] [data-slot="empty-state"]');
    await expect(connections).toBeVisible();
    await expect(connections.getByRole('button', { includeHidden: true })).toHaveCount(0);

    await modeTab(page, 'api').click();
    const collections = page.locator('[data-testid="collections-empty"][data-slot="empty-state"]');
    await expect(collections).toBeVisible();
    await expect(collections.getByRole('button', { includeHidden: true })).toHaveCount(0);
  });

  const icon = (el: UiLocator, name: string) => expect(el.locator(codicon(name))).toBeVisible();

  studioTest('delete is trash in the connection menu', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.connectionsList, response: [PG_CONN] }],
    });

    await (await connectionRow(page, PG_CONN.name)).click({ button: 'right' });
    await icon(page.locator('[data-testid="menu-item-delete"]'), 'trash');
    await page.keyboard.press('Escape');
  });

  studioTest('Duplicate tab shows the files icon', async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: [] });
    await openHttpModeAndNewRequest(page);
    await page.locator('[data-testid="tab"]').first().click({ button: 'right' });
    await icon(page.locator('[data-testid="menu-item-duplicate-tab"]'), 'files');
  });

  studioTest(
    'a refused SQLite test shows the backend catalog text in the file dialog',
    async ({ relaunch }) => {
      const sqlite = {
        ...PG_CONN,
        id: 'conn-sqlite',
        name: 'relative',
        kind: 'sqlite' as const,
        file: 'relative.yaml',
      };
      const { window: page } = await relaunch({
        control: [
          { channel: IPC.connectionsList, response: [sqlite] },
          {
            channel: IPC.connectionConfigFile,
            response: {
              file: 'relative.yaml',
              id: sqlite.id,
              path: '/kira/connections/relative.yaml',
              text: 'name: relative\nkind: sqlite\ndatabase: data/app.db\n',
              hash: 'hash-1',
              problem: null,
              lastGood: false,
              editable: true,
              secrets: [],
            },
          },
          {
            channel: IPC.connectionsTest,
            response: { ok: false, error: 'The database file must be an absolute path.' },
          },
        ],
      });
      await (await connectionRow(page, 'relative')).click({ button: 'right' });
      await page.click('[data-testid="menu-item-edit"]');
      await expect(page.locator('[data-testid="connection-file-dialog"]')).toBeVisible();
      await page.click('[data-testid="connection-test"]');

      await expect(page.locator('[data-testid="connection-test-result"]')).toHaveText(
        'The database file must be an absolute path.',
      );
    },
  );

  studioTest('renamed menu events still open their UI', async ({ relaunch }) => {
    const { window: page } = await relaunch({
      control: [{ channel: IPC.connectionsList, response: [] }],
    });
    await emitWailsEvent(page, IPC.newConnection, null);
    await expect(page.locator('[data-testid="new-connection-dialog"]')).toBeVisible();
    await page.click('[data-testid="new-connection-close"]');
    await expect(page.locator('[data-testid="new-connection-dialog"]')).toHaveCount(0);

    await emitWailsEvent(page, IPC.openSettings, null);
    await expect(page.locator('[data-testid="settings-dialog"]')).toBeVisible();
  });
});
