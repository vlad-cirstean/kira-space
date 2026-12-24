import { scriptRunPreviewSchema } from '@shared/domain/scriptRuns';
import {
  runFormResultSchema,
  scriptFileViewSchema,
  scriptsSnapshotSchema,
} from '@shared/domain/scripts';
import { codeEditorText } from '@workbench/testing/ui/codeEditor';
import { completing } from '@workbench/testing/ui/scenarios/automationsWire';
import { test as baseTest, expect, type UiPage } from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

const test = baseTest.extend({
  relaunch: async ({ relaunch }, use) => {
    await use(completing(relaunch));
  },
});

// Backend half: envflow.TestRunsEnvironment. Same scenario, same contract: a run file binds an
// environment; the form writes one environment edit; the preview lists the environment rows (a
// secret by name, never its value) and the variables the run does not get.

const SC = 'runs-environment';
const origins = { http: 'http://flow.test' };
const list = contract(SC, 'CustomScriptsService.List', {
  schema: scriptsSnapshotSchema,
  origins,
});
const file = contract(SC, 'CustomScriptsService.File#off', { schema: scriptFileViewSchema });
const read = contract(SC, 'CustomScriptsService.Form#read', { schema: runFormResultSchema });
const bound = contract(SC, 'CustomScriptsService.Form#bind', { schema: runFormResultSchema });
const bindArgs = contract<{ edits: unknown[] }>(SC, 'args:CustomScriptsService.Form#bind');
const environments = contract(SC, 'EnvironmentsService.List', { origins });
const preview = (key: string) =>
  contract(SC, `ScriptRunsService.Preview#${key}`, { schema: scriptRunPreviewSchema, origins });

const SECRET = 's3cr3t';

function base(extra: readonly { channel: string; response?: unknown }[] = []) {
  return [
    { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
    { channel: IPC.customScriptsList, response: list },
    { channel: IPC.customScriptsFile, response: file },
    { channel: IPC.customScriptsForm, response: read },
    { channel: IPC.variablesListEnvironments, response: environments },
    ...extra,
  ];
}

const dialog = (page: UiPage) => page.locator('[data-testid="run-file-dialog"]');
const runDialog = (page: UiPage) => page.locator('[data-testid="run-dialog"]');

async function openRunDialog(page: UiPage, scriptId: string): Promise<void> {
  await modeTab(page, 'automations').click();
  await page.locator(`[data-testid="script-${scriptId}"] [data-testid="script-play"]`).click();
  await expect(runDialog(page)).toBeVisible();
}

test('contract: the form binds a run to an environment with one node edit', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({ control: base() });
  await modeTab(page, 'automations').click();
  await page.locator('[data-testid="script-env-off"]').dblclick();
  await expect(dialog(page)).toBeVisible();

  const picker = dialog(page).locator('[data-testid="script-dialog-environment"]');
  await expect(picker).toContainText('Off');
  control.respond(IPC.customScriptsForm, bound);
  await picker.locator('[data-testid="api-environment-select"]').click();
  await page.locator('[data-testid="api-environment-option"][data-value="staging"]').click();

  await expect(picker).toContainText('Staging');
  await expect
    .poll(() =>
      control
        .log()
        .filter((e) => e.channel === IPC.customScriptsForm)
        .map((e) => (e.args as { edits: unknown[] }).edits),
    )
    .toContainEqual(bindArgs.edits);
  await dialog(page).locator('[data-testid="run-file-tab-yaml"]').click();
  await expect
    .poll(() => codeEditorText(dialog(page).locator('[data-testid="run-file-text"]')))
    .toContain('environment: staging');
});

test('contract: a shell run previews its environment rows with a secret by name only', async ({
  relaunch,
}) => {
  const pv = preview('shell');
  const { window: page } = await relaunch({
    control: base([{ channel: IPC.scriptRunsPreview, response: pv }]),
  });
  await openRunDialog(page, 'env-probe');

  const rows = runDialog(page).locator('[data-testid="run-env-row"][data-from="environment"]');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('base_url=http://flow.test/staging');
  await expect(rows.nth(1)).toContainText('token=');
  await expect(rows.nth(1)).toContainText('••••');
  await expect(
    runDialog(page).locator('[data-testid="run-env-row"][data-from="param"]'),
  ).toHaveCount(1);
  await expect(runDialog(page).locator('[data-testid="run-env-skipped"]')).toContainText(
    'bad-name, KIRA_TASK',
  );
  await expect(runDialog(page)).not.toContainText(SECRET);
});

test('contract: a smart run previews plain variables only and says what it withholds', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({
    control: base([{ channel: IPC.scriptRunsPreview, response: preview('smart') }]),
  });
  await openRunDialog(page, 'env-smart');

  const rows = runDialog(page).locator('[data-testid="run-env-row"]');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toContainText('base_url=http://flow.test/staging');
  await expect(runDialog(page).locator('[data-testid="run-env-skipped"]')).toContainText('token');
  await expect(runDialog(page)).not.toContainText(SECRET);
});

test('contract: a binding naming no environment blocks the run', async ({ relaunch }) => {
  const pv = preview('unknown');
  expect(pv.blocker).toContain('ghost');
  const { window: page } = await relaunch({
    control: base([{ channel: IPC.scriptRunsPreview, response: pv }]),
  });
  await openRunDialog(page, 'env-ghost');

  await expect(runDialog(page).locator('[data-testid="run-blocker"]')).toContainText('ghost');
  await expect(runDialog(page).locator('[data-testid="run-start"]')).toBeDisabled();
});
