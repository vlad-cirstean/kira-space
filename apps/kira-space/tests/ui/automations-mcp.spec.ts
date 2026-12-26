import { scriptRunSchema } from '@shared/domain/scriptRuns';
import {
  customScriptSchema,
  runFormResultSchema,
  scriptFileViewSchema,
  scriptMcpServerListSchema,
  scriptsSnapshotSchema,
} from '@shared/domain/scripts';
import { codeEditorText } from '@workbench/testing/ui/codeEditor';
import { selectedText } from '@workbench/testing/ui/driver/web';
import { completing } from '@workbench/testing/ui/scenarios/automationsWire';
import {
  test as baseTest,
  expect,
  type KiraApp,
  type RelaunchOptions,
  scroll,
  settle,
} from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { openSettings } from './studio/support/settings';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';
import { dragSelect, longLog, longLogText, openRunLog, stubClipboard } from './support/logSpecs';
import { expectOn, expectStaysOnAfterClick } from './support/toggleGroup';

const test = baseTest.extend({
  relaunch: async ({ relaunch }, use) => {
    await use(completing(relaunch));
  },
});

const file = (key: string) =>
  contract('runs-form', `file#${key}`, { schema: scriptFileViewSchema });
const form = (key: string) => contract('runs-form', `form#${key}`, { schema: runFormResultSchema });

function list() {
  const valid = contract('runs-file', 'snapshot#valid', { schema: scriptsSnapshotSchema });
  return {
    ...valid,
    scripts: valid.scripts.map((s) => ({ ...s, id: 'ship', name: 'Ship', collection: 'Ops' })),
  };
}

function base(
  formResponse: unknown = form('read'),
  extra: readonly { channel: string; response?: unknown }[] = [],
) {
  return [
    { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
    { channel: IPC.customScriptsList, response: list() },
    { channel: IPC.customScriptsFile, response: file('read') },
    { channel: IPC.customScriptsForm, response: formResponse },
    ...extra,
  ];
}

const dialog = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator('[data-testid="run-file-dialog"]');

async function openDialog(page: import('@workbench/testing/ui/driver/api').UiPage): Promise<void> {
  await modeTab(page, 'automations').click();
  await page.locator('[data-testid="script-ship"]').dblclick();
  await expect(dialog(page)).toBeVisible();
}

test('contract: ticking the box sends an mcp.enabled edit and the YAML tab shows the block', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: base() });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  control.respond(IPC.customScriptsForm, form('mcp'));
  await expect(dialog(page).locator('[data-testid="script-mcp-description"]')).toHaveCount(0);
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.customScriptsForm)
        .flatMap((e) => (e.args as { edits: { path: string[]; value?: unknown }[] }).edits),
    )
    .toContainEqual(expect.objectContaining({ path: ['mcp', 'enabled'], value: true }));
  await dialog(page).locator('[data-testid="run-file-tab-yaml"]').click();
  await expect
    .poll(() => codeEditorText(dialog(page).locator('[data-testid="run-file-text"]')))
    .toContain('mcp:');
});

test('a smart script has no MCP tab', async ({ relaunch }) => {
  const read = form('read');
  const { window: page } = await relaunch({
    control: base({ ...read, value: { ...read.value, kind: 'smart', prompt: 'Check the build' } }),
  });
  await openDialog(page);
  await expect(dialog(page).locator('[data-testid="run-file-tab-script"]')).toBeVisible();
  await expect(dialog(page).locator('[data-testid="run-file-tab-mcp"]')).toHaveCount(0);
});

test('contract: a server from Kira settings lists without a health status', async ({
  relaunch,
}) => {
  const servers = contract('automations-mcp-app', 'ScriptRunsService.McpServers', {
    schema: scriptMcpServerListSchema,
  });
  expect(servers.source).toBe('app');
  const read = form('read');
  const { window: page } = await relaunch({
    control: base({ ...read, value: { ...read.value, kind: 'smart', prompt: 'Check the build' } }, [
      { channel: IPC.scriptRunsMcpServers, response: servers },
    ]),
  });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-smart"]').click();
  const row = dialog(page).locator('[data-testid="smart-mcp-server"][data-server="app-srv"]');
  await expect(row).toBeVisible();
  await expect(row.locator('[data-testid="smart-mcp-status"]')).toHaveCount(0);
});

test('contract: a problem on mcp.run badges the MCP tab and shows on the field', async ({
  relaunch,
}) => {
  const invalid = form('mcpInvalid');
  expect(invalid.problem?.path).toBe('/mcp/run');
  const { window: page, control } = await relaunch({ control: base() });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  control.respond(IPC.customScriptsForm, invalid);
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  await expect(dialog(page).locator('[data-testid="run-file-tab-mcp-errors"]')).toBeVisible();
  await expect(dialog(page).locator('[data-testid="run-file-save"]')).toBeDisabled();
});

test('contract: choosing Long running sends an mcp.mode edit and the YAML tab shows it', async ({
  relaunch,
}) => {
  const long = form('mcpLong');
  const { window: page, control } = await relaunch({ control: base() });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  control.respond(IPC.customScriptsForm, form('mcp'));
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  await expect(dialog(page).locator('[data-testid="script-mcp-mode"]')).toBeVisible();
  // The debounced enable edit must reach the bridge before the response switches to the long form.
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.customScriptsForm)
        .flatMap((e) => (e.args as { edits: { path: string[] }[] }).edits)
        .some((e) => e.path.join('.') === 'mcp.enabled'),
    )
    .toBe(true);
  control.respond(IPC.customScriptsForm, long);
  await dialog(page).locator('[data-testid="script-mcp-long"]').click();
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.customScriptsForm)
        .flatMap((e) => (e.args as { edits: { path: string[]; value?: unknown }[] }).edits),
    )
    .toContainEqual(
      expect.objectContaining({ path: ['mcp', 'mode'], value: 'long', unset: false }),
    );
  await dialog(page).locator('[data-testid="run-file-tab-yaml"]').click();
  await expect
    .poll(() => codeEditorText(dialog(page).locator('[data-testid="run-file-text"]')))
    .toContain('mode: long');
});

test('contract: the run and mode choices are single-select toggles; arrows move focus, Space selects', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: base() });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  control.respond(IPC.customScriptsForm, form('mcpLong'));
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  const mcpEdits = (path: string) =>
    control
      .log()
      .filter((e) => e.channel === IPC.customScriptsForm)
      .flatMap((e) => (e.args as { edits: { path: string[]; value?: unknown }[] }).edits)
      .filter((e) => e.path.join('.') === path);
  await expect.poll(() => mcpEdits('mcp.enabled')).toHaveLength(1);
  control.respond(IPC.customScriptsForm, form('mcp'));

  const prompt = dialog(page).locator('[data-testid="script-mcp-prompt"]');
  const allow = dialog(page).locator('[data-testid="script-mcp-allow"]');
  await expectOn(prompt);
  await allow.click();
  await expect
    .poll(() => mcpEdits('mcp.run'))
    .toEqual([expect.objectContaining({ value: 'allow', unset: false })]);
  await expectStaysOnAfterClick(allow);
  await settle(page, 'a second edit from the same click would be sent in this time', 500);
  expect(mcpEdits('mcp.run')).toHaveLength(1);

  const short = dialog(page).locator('[data-testid="script-mcp-short"]');
  const long = dialog(page).locator('[data-testid="script-mcp-long"]');
  await expectOn(short);
  await short.focus();
  await page.keyboard.press('ArrowRight');
  await expect(long).toBeFocused();
  await expectOn(short);
  await expect(long).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('Space');
  await expect
    .poll(() => mcpEdits('mcp.mode'))
    .toContainEqual(expect.objectContaining({ value: 'long' }));
});

test('contract: a problem on mcp.mode badges the MCP tab and shows on the field', async ({
  relaunch,
}) => {
  const invalid = form('mcpModeInvalid');
  expect(invalid.problem?.path).toBe('/mcp/mode');
  const { window: page, control } = await relaunch({ control: base() });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  control.respond(IPC.customScriptsForm, form('mcp'));
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  control.respond(IPC.customScriptsForm, invalid);
  await dialog(page).locator('[data-testid="script-mcp-long"]').click();
  await expect(dialog(page).locator('[data-testid="run-file-tab-mcp-errors"]')).toBeVisible();
  await expect(dialog(page).locator('[data-testid="script-mcp-mode-error"]')).toBeVisible();
});

test('contract: the settings switch reads the file, applies the edit and saves on the read hash', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: base(form('mcp'), [{ channel: IPC.customScriptsSaveFile, response: file('saved') }]),
  });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP scripts"]');
  const toggle = page.locator('[data-testid="db-mcp-script-toggle-ship"]');
  await expect(toggle).not.toBeChecked();
  await toggle.click();
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.customScriptsSaveFile)?.args)
    .toEqual({ file: 'ship.yaml', text: form('mcp').text, baseHash: file('read').hash });
  expect(control.log().find((e) => e.channel === IPC.customScriptsForm)?.args).toEqual({
    file: 'ship.yaml',
    text: file('read').text,
    edits: [{ path: ['mcp', 'enabled'], value: true, unset: false }],
  });
});

test('Mod+Enter saves the run file from the dialog', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: base(form('mcp'), [{ channel: IPC.customScriptsSaveFile, response: file('saved') }]),
  });
  await openDialog(page);
  await dialog(page).locator('[data-testid="run-file-tab-mcp"]').click();
  await dialog(page).locator('[data-testid="script-mcp-enabled"]').click();
  await expect(dialog(page).locator('[data-testid="run-file-save"]')).toBeEnabled();
  // The web test build's user agent reads as a Mac; the GPUI driver takes Meta as the primary key.
  await page.keyboard.press('Meta+Enter');
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.customScriptsSaveFile)?.args)
    .toEqual({ file: 'ship.yaml', text: form('mcp').text, baseHash: file('read').hash });
});

test('contract: a run started by an agent reads Agent run in Operations', async ({ relaunch }) => {
  const script = contract('automations', 'CustomScriptsService.Create#failed', {
    schema: customScriptSchema,
  });
  const failed = contract('automations', 'ScriptRunsService.Get#failed', {
    schema: scriptRunSchema,
  });
  const running = {
    ...failed,
    id: 'run-mcp',
    trigger: 'mcp',
    state: 'running',
    terminalId: '',
    finishedAt: null,
    outcome: null,
    createdAt: 1_000,
    startedAt: 1_000,
  };
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [script] } },
      { channel: IPC.scriptRunsList, response: [running] },
    ],
  });
  await page.locator('[data-testid="toggle-operations-panel"]').click();
  await expect(
    page.locator('[data-testid="operations-panel"] [data-op-id="run:run-mcp"]'),
  ).toContainText('Agent run');
});

async function openAgentRunLog(relaunch: (options?: RelaunchOptions) => Promise<KiraApp>) {
  const script = contract('automations', 'CustomScriptsService.Create#failed', {
    schema: customScriptSchema,
  });
  const failed = contract('automations', 'ScriptRunsService.Get#failed', {
    schema: scriptRunSchema,
  });
  const running = {
    ...failed,
    id: 'run-mcp',
    trigger: 'mcp',
    state: 'running',
    terminalId: '',
    finishedAt: null,
    outcome: null,
    createdAt: 1_000,
    startedAt: 1_000,
  };
  const { page, log } = await openRunLog(relaunch, script, running, longLog(300));
  await expect(log).toContainText('line 2 of the log');
  return { page, log };
}

test("an agent run's log tab scrolls inside the tab", async ({ relaunch }) => {
  const { page, log } = await openAgentRunLog(relaunch);
  const main = await page.locator('[data-testid="main-view"]').boundingBox();
  const box = await log.boundingBox();
  expect(box!.y + box!.height).toBeLessThanOrEqual(main!.y + main!.height + 1);
  const size = await scroll(log).read();
  expect(size.height > size.clientHeight).toBe(true);
  await log.hover();
  await page.mouse.wheel(0, 2000);
  await expect
    .poll(() =>
      scroll(log)
        .read()
        .then((s) => s.top),
    )
    .toBeGreaterThan(0);
  await scroll(log).to({ top: (await scroll(log).read()).height });
  await expect(log).toContainText('line 300 of the log');
});

test("an agent run's log text selects", async ({ relaunch }) => {
  const { page, log } = await openAgentRunLog(relaunch);
  const rows = log.locator('[data-testid="run-log-line"]');
  const text = await dragSelect(page, rows);
  expect(text).toContain('line 2 of the log');
  expect(text).toContain('line 3 of the log');
  const command = page.locator('[data-testid="script-run-command"]');
  await command.click({ clickCount: 3 });
  expect(await selectedText(page)).toContain(((await command.textContent()) ?? '').trim());
});

test('Copy log copies the whole agent run log as plain text', async ({ relaunch }) => {
  const { page } = await openAgentRunLog(relaunch);
  const clipboard = await stubClipboard(page);
  const button = page.locator('[data-testid="run-log-copy"]');
  await button.click();
  await expect.poll(async () => (await clipboard()).length).toBe(1);
  expect((await clipboard())[0]).toBe(longLogText(300));
  await expect(button).toHaveText('Copied log');
});
