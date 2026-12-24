import type { ControlSnapshot } from '../../ipc/support/types';
import { codicon, expect, part, style, studioTest as test, webEvalAll } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { modeTab } from './support/apiMode';
import {
  container,
  ENDPOINT,
  NO_RESOURCES,
  openDocker,
  setupDocker,
} from './support/dockerFixture';
import { customScript } from './support/scriptFixture';

// Backend half: internal/flows/{termflow,dockerflow}/errors_test.go return the same texts.

const DOWN_STATUS = {
  state: 'unavailable',
  reason: 'daemon-down',
  message: 'connection refused',
  endpoint: ENDPOINT,
};

const CONTAINERS = [
  container('c-web', 'shop-web-1', 'running', {
    composeProject: 'shop',
    composeService: 'web',
    origin: 'compose',
    originName: 'shop',
  }),
  container('c-old', 'old-job', 'exited'),
];

async function dockerPage(
  relaunch: Parameters<typeof setupDocker>[0],
  handlers: Record<string, (args: unknown) => unknown> = {},
  status?: unknown,
) {
  const { page } = await setupDocker(relaunch, {
    status,
    containers: CONTAINERS,
    detail: {},
    handlers: { ...NO_RESOURCES, ...handlers },
  });
  return page;
}

const SCRIPT = customScript({
  name: 'Dev server',
  command: 'npm run dev {topic}',
  workingDir: '/tmp/demo',
  dirMode: 'fixed',
  color: 'green',
});

const AUTOMATIONS_COMMON: ControlSnapshot[] = [
  {
    channel: IPC.scriptRunsResolveDir,
    response: {
      path: SCRIPT.workingDir,
      mode: 'fixed',
      base: '',
      blocker: '',
      branch: '',
      pending: false,
    },
  },
  { channel: IPC.scriptRunsNextFires, response: [] },
];

test('automations front door is a module start with one new-script action', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: [] });
  await modeTab(page, 'automations').click();

  const start = page.locator('[data-testid="automations-start"]');
  await expect(start).toBeVisible();
  await expect(start).toHaveAttribute('data-slot', 'module-start');
  await expect(start.locator('[data-testid="automations-start-new"]')).toBeVisible();
});

test('docker unavailable state is an empty state with a Retry button', async ({ relaunch }) => {
  const page = await dockerPage(relaunch, {}, DOWN_STATUS);
  await openDocker(page);

  const state = page.locator('[data-testid="docker-unavailable"]');
  await expect(state).toBeVisible();
  await expect(state).toHaveAttribute('data-slot', 'empty-state');
  await expect(state.locator('[data-testid="docker-retry"]')).toBeVisible();
});

// Class names, box shadows and highlight spans are facts of the web rendering only.
test('docker origin icons are codicons, not lucide svgs', { tag: '@web' }, async ({ relaunch }) => {
  const { page, docker } = await setupDocker(relaunch, {
    containers: CONTAINERS,
    detail: {},
    handlers: NO_RESOURCES,
  });
  await openDocker(page);
  await expect(page.locator('[data-testid="docker-engine-cpu"]')).not.toHaveClass(/text-kira-xl/);

  const icon = page.locator('[data-testid="docker-group-icon"]').first();
  await expect(icon).toBeVisible();
  await expect(icon.locator(`${codicon()}`)).toBeVisible();
  // shadcn's checkbox draws its check mark with lucide; every other glyph is a codicon.
  const stray = await webEvalAll(
    page.locator(`[data-testid="docker-panel"] ${part('lucide-icon')}`),
    (els) => els.filter((el) => !el.closest('[data-slot^="checkbox"]')).length,
  );
  expect(stray).toBe(0);

  const running = page.locator('[data-testid="docker-row"][data-name="shop-web-1"]');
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

test('a failed container start shows the catalog text from the backend', async ({ relaunch }) => {
  const page = await dockerPage(relaunch, {
    Start: () => ({
      error: { code: 'E_NOT_FOUND', message: 'That Docker item no longer exists.' },
    }),
  });
  await openDocker(page);
  await page.locator('[data-testid="docker-row"][data-name="old-job"]').click();
  await page.locator('[data-testid="docker-action-start"]').click();

  await expect(page.locator('[data-testid="docker-action-error"]')).toHaveText(
    'That Docker item no longer exists.',
  );
});

test('the run dialog shows the backend text when a task is refused in Studio', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: [
      ...AUTOMATIONS_COMMON,
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
      {
        channel: IPC.scriptRunsPreview,
        error: { code: 'E_BAD_REQUEST', message: 'Tasks exist only in Kira Space.' },
      },
    ],
  });
  await modeTab(page, 'automations').click();
  await page.locator(`[data-testid="script-${SCRIPT.id}"] [data-testid="script-play"]`).click();

  await expect(page.locator('[data-testid="run-preview-error"]')).toHaveText(
    'Tasks exist only in Kira Space.',
  );
});
