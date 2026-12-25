import { scriptRunSchema } from '@shared/domain/scriptRuns';
import { customScriptSchema } from '@shared/domain/scripts';
import { replaceCodeEditorText } from '@workbench/testing/ui/codeEditor';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, part, style, studioTest as test, type UiPage } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { modeTab } from './support/apiMode';
import { attributeOfEach } from './support/attributes';
import { container, NO_RESOURCES, openDocker, setupDocker } from './support/dockerFixture';

const CONTAINERS = [container('c-a', 'alpha', 'running'), container('c-b', 'bravo', 'running')];

async function dockerPage(relaunch: Parameters<typeof setupDocker>[0]) {
  const { page, docker } = await setupDocker(relaunch, {
    containers: CONTAINERS,
    detail: {},
    handlers: NO_RESOURCES,
  });
  await openDocker(page);
  return { page, docker };
}

const row = (page: UiPage, name: string) =>
  page.locator(`[data-testid="docker-row"][data-name="${name}"]`);

async function openLogs(page: UiPage, docker: Awaited<ReturnType<typeof dockerPage>>['docker']) {
  await row(page, 'alpha').dblclick();
  await expect(page.locator('[data-testid="docker-logs"]')).toBeVisible();
  await expect.poll(() => docker.calls('LogsOpen').length).toBeGreaterThan(0);
  return (docker.calls('LogsOpen')[0].args as { streamId: string }).streamId;
}

// The palette's colours for ANSI 31 and 32.
const ANSI_RED = 'rgb(187, 0, 0)';
const ANSI_GREEN = 'rgb(0, 187, 0)';

test('docker logs: ANSI colour renders as styled spans', async ({ relaunch }) => {
  const { page, docker } = await dockerPage(relaunch);
  const streamId = await openLogs(page, docker);
  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId,
    lines: [{ stream: 'stdout', text: '\u001b[31mred\u001b[0m plain' }],
    ended: false,
  });
  const line = page.locator('[data-testid="docker-log-line"]').first();
  await expect(line).toContainText('red plain');
  const coloured = line.locator(`${part('ansi-span')}`, { hasText: 'red' }).first();
  await expect.poll(() => style(coloured, 'color')).toBe(ANSI_RED);
});

test('docker logs: filter keeps matching lines and marks them', async ({ relaunch }) => {
  const { page, docker } = await dockerPage(relaunch);
  const streamId = await openLogs(page, docker);
  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId,
    lines: [
      { stream: 'stdout', text: 'boom one' },
      { stream: 'stdout', text: 'quiet' },
      { stream: 'stdout', text: 'boom two' },
    ],
    ended: false,
  });
  const field = page.locator('[data-testid="docker-logs-filter"]');
  const rows = page.locator('[data-testid="docker-log-line"]');
  await field.fill('boom');
  await expect(rows).toHaveCount(2);
  await expect(page.locator(`[data-testid="docker-log-line"] ${part('text-mark')}`)).toHaveCount(2);
  await expect(page.locator('[data-testid="docker-logs-matches"]')).toHaveText('2 of 3 lines');
  await field.press('Escape');
  await expect(rows).toHaveCount(3);
});

test('docker rows: Enter opens the Logs tab, right-click selects the container', async ({
  relaunch,
}) => {
  const { page } = await dockerPage(relaunch);

  await row(page, 'bravo').click({ button: 'right' });
  await expect(row(page, 'bravo')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Escape');

  await row(page, 'alpha').focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-testid="docker-container-detail"]')).toBeVisible();
  await expect(page.locator('[data-testid="docker-logs"]')).toBeVisible();
});

const SCRIPT_CONTROL: ControlSnapshot[] = [
  {
    channel: IPC.customScriptsList,
    response: {
      collections: [],
      scripts: [
        customScriptSchema.parse({
          id: 'draft',
          name: 'draft',
          kind: 'script',
          command: 'true',
          params: [],
          smart: null,
          schedule: null,
          dirMode: 'kira',
          workingDir: '',
          color: 'blue',
          collection: '',
          useAdeDir: false,
          sortOrder: 0,
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
          savedSecrets: [],
          environment: '',
          mcp: null,
        }),
      ],
    },
  },
  {
    channel: IPC.customScriptsFile,
    response: {
      file: 'draft.yaml',
      id: 'draft',
      path: '/kira/runs/draft.yaml',
      text: 'name: draft\n',
      hash: 'h1',
      problem: null,
      lastGood: false,
      editable: true,
    },
  },
  {
    channel: IPC.customScriptsForm,
    response: { text: 'name: x\n', value: null, problem: null },
  },
  { channel: IPC.scriptRunsNextFires, response: [1_900_000_000_000] },
];

test('run file dialog: Escape on unsaved edits asks to discard first', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: SCRIPT_CONTROL });
  await modeTab(page, 'automations').click();
  await page.locator('[data-testid="script-draft"]').dblclick();
  const dialog = page.locator('[data-testid="run-file-dialog"]');
  await expect(dialog).toBeVisible();
  await dialog.locator('[data-testid="run-file-tab-yaml"]').click();

  await replaceCodeEditorText(
    page,
    dialog.locator('[data-testid="run-file-text"]'),
    'name: changed\n',
  );
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="confirm-dialog"]')).toBeVisible();
  await page.locator('[data-testid="confirm-dialog-close"]').click();
  await expect(dialog).toBeVisible();

  await page.keyboard.press('Escape');
  await page.locator('[data-testid="confirm-dialog-confirm"]').click();
  await expect(dialog).toHaveCount(0);
});

test('contract: the run log keeps ANSI colour', async ({ relaunch }) => {
  const script = contract('schedule-confirm', 'CustomScriptsService.Create', {
    schema: customScriptSchema,
  });
  const preview = contract<{ dir: { path: string } }>(
    'schedule-confirm',
    'ScriptRunsService.SchedulePreview',
  );
  const done = contract('schedule-confirm', 'ScriptRunsService.Get#done', {
    schema: scriptRunSchema,
  });
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [script] } },
      { channel: IPC.scriptRunsResolveDir, response: preview.dir },
      { channel: IPC.scriptRunsNextFires, response: [1_900_000_000_000] },
      { channel: IPC.scriptRunsSchedulePreview, response: preview },
      {
        channel: IPC.scriptRunsReadLog,
        response: { chunks: [{ text: '\u001b[32mgreen\u001b[0m tail' }], truncated: false },
      },
    ],
  });
  await modeTab(page, 'automations').click();
  await emitWailsEvent(page, IPC.scriptRunsChanged, {
    ...done,
    createdAt: 2_000,
    startedAt: 2_000,
    finishedAt: 3_000,
  });
  await page.locator('[data-testid="toggle-operations-panel"]').click();
  await page.locator(`[data-op-id="run:${done.id}"]`).click({ button: 'right' });
  await page.locator('[data-testid="menu-item-open-run"]').click();
  const log = page.locator('[data-testid="script-run-view"] [data-testid="run-log"]');
  await expect(log).toContainText('green tail');
  const coloured = log.locator(`${part('ansi-span')}`, { hasText: 'green' }).first();
  await expect.poll(() => style(coloured, 'color')).toBe(ANSI_GREEN);
});

test('tab strip: Alt+ArrowRight moves the focused tab one place', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } }],
  });
  await modeTab(page, 'automations').click();
  for (let i = 0; i < 2; i++) {
    await page.locator('[data-testid="tab-strip-new"]').click();
  }
  const chips = page.locator('[data-testid="tab-strip-row"] [data-testid="tab"]');
  await expect(chips).toHaveCount(2);
  const order = () => attributeOfEach(chips, 'data-tab-id');
  const [first, second] = (await order()) as string[];

  await chips.first().getByRole('button').first().focus();
  await page.keyboard.press('Alt+ArrowRight');
  await expect.poll(order).toEqual([second, first]);
});
