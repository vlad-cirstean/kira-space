import en from '../../../../../packages/theme/src/i18n/en.json';
import {
  codicon,
  expect,
  part,
  style,
  studioTest as test,
  type UiPage,
  webEvalAll,
} from '../fixtures';
import { contract } from '../support/contract';
import { emitWailsEvent } from '../support/mockRuntime';
import { modeTab } from './support/apiMode';
import {
  container,
  ENDPOINT,
  OK_STATUS,
  openContainer,
  openDocker,
  seedContainers,
  setupDocker,
} from './support/dockerFixture';
import { assertTooltipShows } from './support/tooltip';

const DOWN_STATUS = {
  state: 'unavailable',
  reason: 'daemon-down',
  message: 'connection refused',
  endpoint: ENDPOINT,
};

const contexts = () => [
  { name: 'default', host: 'unix:///var/run/docker.sock', description: '', current: true },
  {
    name: 'colima',
    host: 'unix:///Users/me/.colima/default/docker.sock',
    description: '',
    current: false,
  },
  { name: 'remote', host: 'tcp://10.0.0.5:2376', description: '', current: false },
];

const execOpenArgs = () =>
  contract<Record<string, unknown>>('docker-exec', 'args:DockerService.ExecOpen');

test('daemon down shows the unavailable state; Retry refetches and renders the lists', async ({
  relaunch,
}) => {
  const { page, docker, state } = await setupDocker(relaunch, { status: DOWN_STATUS });
  await openDocker(page);

  await expect(page.locator('[data-testid="docker-unavailable"]')).toBeVisible();
  await expect(page.locator('[data-testid="docker-unavailable"]')).toContainText('isn’t running');

  state.status = OK_STATUS;
  await page.locator('[data-testid="docker-retry"]').click();

  await expect(page.locator('[data-testid="docker-container-list"]')).toBeVisible();
  expect(
    docker.calls('Status').some((c) => (c.args as { refresh?: boolean }).refresh === true),
  ).toBe(true);
});

test('containers group by Compose project; show-stopped and search filter the list', async ({
  relaunch,
}) => {
  const { page } = await setupDocker(relaunch);
  await openDocker(page);

  const rows = page.locator('[data-testid="docker-row"]');
  await expect(page.locator('[data-testid="docker-group"]')).toHaveCount(1);
  await expect(page.locator('[data-testid="docker-group"]')).toContainText('shop');
  await expect(rows).toHaveCount(4);

  await page.locator('[data-testid="docker-show-stopped"]').click();
  await expect(rows).toHaveCount(3);
  await expect(page.locator('[data-testid="docker-row"][data-name="old-job"]')).toHaveCount(0);

  await page.locator('[data-testid="toggle-search"]').click();
  await page.locator('[data-testid="tree-search"]').fill('db');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveAttribute('data-name', 'shop-db-1');
});

test('Stop calls the bound method and the row updates after a changed event', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);

  const row = page.locator('[data-testid="docker-row"][data-name="solo"]');
  await expect(row).toHaveAttribute('data-container-state', 'running');
  await row.hover();
  await row.locator('[data-testid="docker-row-stop"]').click();

  await expect.poll(() => docker.calls('Stop').length).toBe(1);
  expect(docker.calls('Stop')[0].args).toEqual({ id: 'c-solo' });

  await emitWailsEvent(page, 'kira:docker:changed', { kinds: ['container'] });
  await expect(row).toHaveAttribute('data-container-state', 'exited');
});

test('stats events reach the overview, not the side list; leaving the mode unsubscribes and unwatches', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);

  await expect.poll(() => docker.calls('StatsSubscribe').length).toBeGreaterThan(0);
  await emitWailsEvent(page, 'kira:docker:stats', {
    samples: [
      {
        id: 'c-solo',
        cpuPercent: 12.5,
        memUsage: 1_048_576,
        memLimit: 8_388_608,
        memPercent: 12.5,
        netRx: 0,
        netTx: 0,
        blockRead: 0,
        blockWrite: 0,
        pids: 1,
        at: 1,
      },
    ],
  });
  await expect(page.locator('[data-testid="docker-engine-cpu"]')).toContainText('12.5%');
  for (const id of ['docker-row-cpu', 'docker-row-mem', 'docker-usage-bar']) {
    await expect(
      page.locator(`[data-testid="docker-container-list"] [data-testid="${id}"]`),
    ).toHaveCount(0);
  }

  await modeTab(page, 'studio').click();
  await expect.poll(() => docker.calls('StatsUnsubscribe').length).toBeGreaterThan(0);
  await expect.poll(() => docker.calls('Unwatch').length).toBeGreaterThan(0);
});

test('logs: stream args, appended lines, filter, stderr styling, timestamps reopen', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'logs');

  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  const first = docker.calls('LogsOpen')[0].args as {
    streamId: string;
    containerId: string;
    tail: number;
    timestamps: boolean;
    follow: boolean;
  };
  expect(first).toMatchObject({
    containerId: 'c-solo',
    tail: 1000,
    timestamps: false,
    follow: true,
  });

  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId: first.streamId,
    lines: [
      { stream: 'stdout', text: 'hello world' },
      { stream: 'stderr', text: 'boom failure' },
    ],
    ended: false,
  });
  const lines = page.locator('[data-testid="docker-log-line"]');
  await expect(lines).toHaveCount(2);
  await expect(lines.nth(1)).toHaveAttribute('data-stream', 'stderr');
  expect(await style(lines.nth(1), 'color')).not.toBe(await style(lines.first(), 'color'));

  await page.locator('[data-testid="docker-logs-filter"]').fill('boom');
  await expect(lines).toHaveCount(1);
  await expect(page.locator('[data-testid="docker-logs-matches"]')).toHaveText('1 of 2 lines');

  await page.locator('[data-testid="docker-logs-timestamps"]').click();
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(2);
  expect((docker.calls('LogsOpen')[1].args as { timestamps: boolean }).timestamps).toBe(true);
  expect(docker.calls('LogsClose').length).toBeGreaterThan(0);
});

test('contract: terminal: exec opens for the container, input is written, closing the chip closes it', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'terminal');

  await page.locator('[data-testid="docker-exec-new"]').click();
  await expect.poll(() => docker.calls('ExecOpen').length).toBe(1);
  const sent = docker.calls('ExecOpen')[0].args as Record<string, unknown>;
  expect(sent).toMatchObject({ containerId: 'c-solo' });
  expect(Object.keys(sent).sort()).toEqual(Object.keys(execOpenArgs()).sort());
  await expect(page.locator(part('terminal-rows'))).toBeVisible();

  await page.locator(part('terminal-input')).focus();
  await page.keyboard.type('ls');
  await expect.poll(() => docker.calls('ExecWrite').length).toBeGreaterThan(0);

  await page.locator('[data-testid="docker-exec-close"]').click();
  await expect.poll(() => docker.calls('ExecClose').length).toBe(1);
});

test('contract: terminal: no session opens until New session is clicked; sessions survive tab switches', async ({
  relaunch,
}) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'terminal');

  await expect(page.locator('[data-testid="docker-exec-empty"]')).toBeVisible();
  await expect(page.locator('[data-testid="docker-exec-chip"]')).toHaveCount(0);
  expect(docker.calls('ExecOpen')).toHaveLength(0);
  await page.locator('[data-testid="docker-tab-logs"]').click();
  await page.locator('[data-testid="docker-tab-terminal"]').click();
  await expect(page.locator('[data-testid="docker-exec-empty"]')).toBeVisible();
  expect(docker.calls('ExecOpen')).toHaveLength(0);

  await page.locator('[data-testid="docker-exec-new"]').focus();
  await page.keyboard.press('Enter');
  await expect.poll(() => docker.calls('ExecOpen').length).toBe(1);
  expect(Object.keys(docker.calls('ExecOpen')[0].args as object).sort()).toEqual(
    Object.keys(execOpenArgs()).sort(),
  );
  await expect(page.locator('[data-testid="docker-exec-chip"]')).toHaveCount(1);
  await expect(page.locator(part('terminal-rows'))).toBeVisible();

  await page.locator('[data-testid="docker-tab-logs"]').click();
  await page.locator('[data-testid="docker-tab-terminal"]').click();
  await expect(page.locator('[data-testid="docker-exec-chip"]')).toHaveCount(1);
  expect(docker.calls('ExecOpen')).toHaveLength(1);

  await page.locator('[data-testid="docker-exec-close"]').click();
  await expect.poll(() => docker.calls('ExecClose').length).toBe(1);
  await expect(page.locator('[data-testid="docker-exec-empty"]')).toBeVisible();
  expect(docker.calls('ExecOpen')).toHaveLength(1);
});

test('engine dropdown items do not overlap', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch, { handlers: { Contexts: contexts } });
  await openDocker(page);
  await page.getByTestId('docker-panel').getByTestId('docker-endpoint-chip').click();
  await expect(page.locator('[data-testid="docker-context-option"]')).toHaveCount(3);

  const boxes = await Promise.all(
    (await page.locator('[data-testid="docker-context-option"]').all()).map((el) =>
      el.boundingBox(),
    ),
  );
  for (let i = 1; i < boxes.length; i++) {
    const above = boxes[i - 1];
    expect(boxes[i]?.y ?? 0).toBeGreaterThanOrEqual((above?.y ?? 0) + (above?.height ?? 0) - 0.5);
  }
});

/** Menu items whose text spills out, or that overlap the one above. */
const menuItemProblems = (page: UiPage) =>
  webEvalAll(
    page.locator('[data-testid="docker-context-menu"] [role="menuitemradio"]'),
    (items) => {
      const problems: string[] = [];
      let prevBottom = Number.NEGATIVE_INFINITY;
      for (const item of items) {
        const r = item.getBoundingClientRect();
        if (r.top < prevBottom - 0.5) problems.push('items overlap');
        prevBottom = r.bottom;
        for (const span of item.querySelectorAll('span')) {
          const s = span.getBoundingClientRect();
          if (s.top < r.top - 0.5 || s.bottom > r.bottom + 0.5) problems.push('text spills');
        }
      }
      return problems;
    },
  );

test('web styling: engine dropdown text stays inside its item', { tag: '@web' }, async ({
  relaunch,
}) => {
  const { page } = await setupDocker(relaunch, { handlers: { Contexts: contexts } });
  await openDocker(page);
  await page.getByTestId('docker-panel').getByTestId('docker-endpoint-chip').click();
  await expect(page.locator('[data-testid="docker-context-option"]')).toHaveCount(3);
  expect(await menuItemProblems(page)).toEqual([]);
});

test('images, volumes and networks list; "used by" selects the container', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch);
  await openDocker(page);

  await page.locator('[data-testid="docker-section-images"]').click();
  await expect(page.locator('[data-testid="docker-row"]')).toHaveCount(2);
  await page.locator('[data-testid="docker-section-networks"]').click();
  await expect(page.locator('[data-testid="docker-row"]')).toHaveCount(1);

  await page.locator('[data-testid="docker-section-volumes"]').click();
  await page.locator('[data-testid="docker-row"]').click();
  await expect(page.locator('[data-testid="docker-resource-detail"]')).toHaveAttribute(
    'data-kind',
    'volume',
  );
  await page.locator('[data-testid="docker-used-by"]').click();
  await expect(page.locator('[data-testid="docker-container-detail"]')).toBeVisible();
  await expect(page.locator('[data-testid="docker-detail-name"]')).toHaveText('shop-db-1');
});

test('the tab strip is hidden in Docker mode and back elsewhere', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch);
  await expect(page.locator('[data-testid="tab-strip"]')).toBeVisible();

  await openDocker(page);
  await expect(page.locator('[data-testid="tab-strip"]')).toHaveCount(0);

  await modeTab(page, 'studio').click();
  await expect(page.locator('[data-testid="tab-strip"]')).toBeVisible();
});

test('engine overview tabulates containers with humanized stats; section tabs share one row', async ({
  relaunch,
}) => {
  const { page } = await setupDocker(relaunch);
  await openDocker(page);

  const tabs = page.locator(
    '[data-testid="docker-section-containers"], [data-testid="docker-section-images"], [data-testid="docker-section-volumes"], [data-testid="docker-section-networks"]',
  );
  await expect(tabs).toHaveCount(4);
  const tops = await Promise.all(
    (await tabs.all()).map(async (el) => Math.round((await el.boundingBox())?.y ?? Number.NaN)),
  );
  expect(new Set(tops).size).toBe(1);

  await expect(page.locator('[data-testid="docker-engine-overview"]')).toBeVisible();
  await expect(page.locator('[data-testid="docker-engine-mem"]')).toHaveText('0 B');
  await expect(page.locator('[data-testid="docker-table-row"]')).toHaveCount(4);

  await emitWailsEvent(page, 'kira:docker:stats', {
    samples: [
      {
        id: 'c-db',
        cpuPercent: 3.2,
        memUsage: 1.5 * 1024 ** 3,
        memLimit: 16 * 1024 ** 3,
        memPercent: 9.4,
        netRx: 0,
        netTx: 0,
        blockRead: 0,
        blockWrite: 0,
        pids: 1,
        at: 1,
      },
    ],
  });
  await expect(page.locator('[data-testid="docker-engine-mem"]')).toHaveText('1.5 GB');
  await expect(
    page.locator('[data-testid="docker-table-row"][data-name="shop-db-1"]'),
  ).toContainText('1.5 GB');

  await page.locator('[data-testid="docker-table-row"][data-name="solo"]').click();
  await expect(page.locator('[data-testid="docker-detail-name"]')).toHaveText('solo');
  await page.locator('[data-testid="docker-overview-home"]').click();
  await expect(page.locator('[data-testid="docker-engine-overview"]')).toBeVisible();
});

test('start is green, stop is red, and a selected row has no bar', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch);
  await openDocker(page);

  const stopped = page.locator('[data-testid="docker-row"][data-name="old-job"]');
  const running = page.locator('[data-testid="docker-row"][data-name="solo"]');
  await stopped.hover();
  await expect(stopped.locator('[data-testid="docker-row-start"]')).toHaveAttribute(
    'data-tone',
    'ok',
  );
  await running.hover();
  await expect(running.locator('[data-testid="docker-row-stop"]')).toHaveAttribute(
    'data-tone',
    'error',
  );

  await running.click();
  await expect(running).toHaveAttribute('data-selected', 'true');
});

// Class names, box shadows and highlight spans are facts of the web rendering only.
test('web styling: log matches, type scale, icon size and selection without a bar', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { page, docker } = await setupDocker(relaunch);
  await openDocker(page);
  await expect(page.locator('[data-testid="docker-engine-cpu"]')).not.toHaveClass(/text-kira-xl/);

  const running = page.locator('[data-testid="docker-row"][data-name="solo"]');
  await running.click();
  expect(await style(running, 'box-shadow')).toBe('none');
  await expect(page.locator(`[data-testid="docker-action-start"] ${codicon()}`)).toHaveCSS(
    'font-size',
    '13px',
  );

  await page.locator('[data-testid="docker-tab-logs"]').click();
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  const { streamId } = docker.calls('LogsOpen')[0].args as { streamId: string };
  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId,
    lines: [{ stream: 'stderr', text: 'boom failure' }],
    ended: false,
  });
  const line = page.locator('[data-testid="docker-log-line"]');
  await expect(line).toHaveClass(/text-error/);
  await page.locator('[data-testid="docker-logs-filter"]').fill('boom');
  await expect(line.locator(part('text-mark'))).toHaveText('boom');
});

test('row tooltips come from one shared tooltip', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch, {
    handlers: {
      Containers: () => [
        ...seedContainers(),
        container('c-dev', 'dev-box', 'running', { origin: 'devcontainer', originName: 'x' }),
      ],
    },
  });
  await openDocker(page);

  const list = page.locator('[data-testid="docker-container-list"]');
  await expect(list.locator('[data-slot="tooltip-trigger"]')).toHaveCount(0);

  const { common, docker } = en;
  await assertTooltipShows(
    page,
    list.locator('[data-name="solo"] [data-testid="docker-row-stop"]'),
    common.action.stop.label,
  );
  await assertTooltipShows(
    page,
    list.locator('[data-project="shop"] [data-testid="docker-group-start"]'),
    common.action.startAll.label,
  );
  await assertTooltipShows(
    page,
    list.locator('[data-name="dev-box"] [data-testid="docker-origin-icon"]'),
    docker.origin.devcontainerNamed.tooltip.replace('{name}', 'x'),
  );
});
