import {
  runFormResultSchema,
  scriptFileViewSchema,
  scriptsSnapshotSchema,
} from '@shared/domain/scripts';
import { part } from '@workbench/testing/ui/driver/parts';
import { completing } from '@workbench/testing/ui/scenarios/automationsWire';
import { test as baseTest, expect } from './fixtures';
import { modeTab } from './studio/support/apiMode';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

const test = baseTest.extend({
  relaunch: async ({ relaunch }, use) => {
    await use(completing(relaunch));
  },
});

// The command box of a run file knows the variables it names: it suggests them, colours and
// explains them, and lists what a run gets for each.

const SC = 'runs-environment';
const origins = { http: 'http://flow.test' };
const list = contract(SC, 'CustomScriptsService.List', { schema: scriptsSnapshotSchema, origins });
const file = contract(SC, 'CustomScriptsService.File#off', { schema: scriptFileViewSchema });
const read = contract(SC, 'CustomScriptsService.Form#read', { schema: runFormResultSchema });

const COMMAND = 'echo $KIRA_PARAM_NOTE $KIRA_BRANCH $KIRA_PARAM_TOKEN $KIRA_PARAM_GHOST';

const form = {
  ...read,
  value: {
    ...(read.value as object),
    command: COMMAND,
    params: [
      { name: 'note', type: 'text', default: 'hi' },
      { name: 'token', type: 'text', secret: true },
    ],
  },
};

test('the command field suggests, colours and explains variables', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.scriptRunsRestoreState, response: { items: [] } },
      { channel: IPC.customScriptsList, response: list },
      { channel: IPC.customScriptsFile, response: file },
      { channel: IPC.customScriptsForm, response: form },
    ],
  });
  await modeTab(page, 'automations').click();
  await page.locator('[data-testid="script-env-off"]').dblclick();
  const dialog = page.locator('[data-testid="run-file-dialog"]');
  const field = dialog.locator('[data-testid="script-dialog-command"]');
  await expect(field).toHaveValue(COMMAND);

  const uses = dialog.locator('[data-testid="script-dialog-uses"]');
  const chip = (name: string) => uses.locator(`[data-testid="var-chip"][data-var="${name}"]`);
  await expect(chip('note')).toContainText('hi');
  await expect(chip('branch')).toContainText('From the task');
  await expect(chip('token')).toContainText('Asked at run');
  await expect(uses.locator('[data-testid="var-chip"]')).toHaveCount(3);

  await expect(dialog.locator(part('editor-var'))).toHaveCount(3);
  await expect(dialog.locator(part('editor-var-unknown'))).toHaveCount(1);

  const box = await dialog.locator(part('editor-var')).first().boundingBox();
  if (!box) throw new Error('variable has no box');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const hover = page.locator('[data-testid="autocomplete-hover"]');
  await expect(hover).toContainText('Parameter note');
  await expect(hover).toContainText('Default: hi');
  await page.mouse.move(0, 0);
  await expect(hover).toHaveCount(0);

  await field.fill('echo ');
  await field.pressSequentially('$KIRA_PARAM_T');
  const options = page.locator(part('completion-list')).getByRole('option');
  await expect(options).toHaveCount(1);
  await options.first().click();
  await expect(field).toHaveValue('echo $KIRA_PARAM_TOKEN');
  await expect(uses.locator('[data-testid="var-chip"]')).toHaveCount(1);
});
