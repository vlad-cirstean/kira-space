import { codeEditorText, replaceCodeEditorText } from '@workbench/testing/ui/codeEditor';
import { expect, test } from './fixtures';
import { openWorkflows } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Playbooks: markdown files in the workflows folder. Payloads from contract ade-playbooks;
// backend half: adeflow TestPlaybook*.

const SCENARIO = 'ade-playbooks';
const t = (id: string) => `[data-testid="${id}"]`;
const listing = contract(SCENARIO, 'AdeTaskService.Workflows#playbooks');
const withPlaybooks = { channel: IPC.adeTaskWorkflows, response: listing };
const row = (file: string) => `${t('ade-wf-row')}[data-file="${file}"]`;
const text = (key: string) => contract<{ text: string }>(SCENARIO, key).text;
const refused = (key: string) =>
  JSON.parse(contract<string>(SCENARIO, `error:${key}`)) as { code: string; message: string };

test('the list shows playbooks with their phases above the old engine workflows', async ({
  relaunch,
}) => {
  const { window: page } = await openWorkflows(relaunch, [withPlaybooks]);
  const playbooks = page.locator(t('ade-wf-playbooks'));
  await expect(playbooks).toBeVisible();
  await expect(page.locator(t('ade-wf-old-engine'))).toBeVisible();
  await expect(page.locator(row('alpha.md')).locator(t('ade-wf-row-steps'))).toHaveText(
    'One › Two',
  );
  await expect(page.locator(row('bad.md')).locator(t('ade-wf-row-error'))).toHaveCount(1);
  await expect(page.locator(row('flow.yaml'))).toHaveCount(1);
  await expect(page.locator(row('README.md'))).toHaveCount(0);
  await expect(page.locator(t('ade-wf-row'))).toHaveCount(5);
});

test('a playbook opens in the markdown editor; typing then Cmd+S saves the text', async ({
  relaunch,
}) => {
  const { window: page, control } = await openWorkflows(relaunch, [withPlaybooks]);
  await page.locator(row('alpha.md')).click();
  const area = page.locator(t('ade-wf-md'));
  await expect(area).toBeVisible();
  await expect.poll(() => codeEditorText(area)).toBe(text('AdeTaskService.PlaybookText#new'));
  const next = `${await codeEditorText(area)}\n## Tag\n`;
  await replaceCodeEditorText(page, area, next);
  expect(calls(control, IPC.adeTaskSavePlaybook)).toHaveLength(0);
  await area.locator('.view-lines').click();
  await page.keyboard.press('Meta+s');
  await expect.poll(() => calls(control, IPC.adeTaskSavePlaybook)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSavePlaybook)[0]?.args).toMatchObject({
    fileName: 'alpha.md',
    text: next,
  });
});

test('a save refused for a changed file offers Reload and Overwrite', async ({ relaunch }) => {
  const error = refused('AdeTaskService.SavePlaybook#conflict');
  const { window: page, control } = await openWorkflows(relaunch, [
    withPlaybooks,
    { channel: IPC.adeTaskSavePlaybook, error },
  ]);
  await page.locator(row('alpha.md')).click();
  const area = page.locator(t('ade-wf-md'));
  await replaceCodeEditorText(page, area, `${await codeEditorText(area)}\nmore\n`);
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSavePlaybook)).toHaveLength(1);
  await expect(page.locator(t('ade-wf-save-error'))).toContainText(error.message);
  await page.locator(t('ade-wf-overwrite')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSavePlaybook)).toHaveLength(2);
  await page.locator(t('ade-wf-reload')).click();
  await expect(page.locator(t('ade-wf-save-error'))).toHaveCount(0);
  await expect(page.locator(t('ade-wf-save'))).toBeDisabled();
});

test('Convert sends the entry path and opens the new playbook; it is off when the .md exists', async ({
  relaunch,
}) => {
  const converted = contract(SCENARIO, 'AdeTaskService.ImportPlaybook#converted');
  const { window: page, control } = await openWorkflows(relaunch, [
    withPlaybooks,
    { channel: IPC.adeTaskImportPlaybook, response: converted },
  ]);
  await page.locator(row('same.yaml')).click();
  await expect(page.locator(t('ade-wf-convert'))).toBeDisabled();
  await page.locator(row('flow.yaml')).click();
  await expect(page.locator(t('ade-wf-convert'))).toBeEnabled();
  control.respond(
    IPC.adeTaskPlaybookText,
    contract(SCENARIO, 'AdeTaskService.PlaybookText#converted'),
  );
  await page.locator(t('ade-wf-convert')).click();
  await expect.poll(() => calls(control, IPC.adeTaskImportPlaybook)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskImportPlaybook)[0]?.args).toEqual({
    path: '/home/test/.kira-space/config/workflows/flow.yaml',
  });
  await expect
    .poll(() => codeEditorText(page.locator(t('ade-wf-md'))))
    .toBe(text('AdeTaskService.PlaybookText#converted'));
});

test('Import sends the typed path and shows the backend error for a bad extension', async ({
  relaunch,
}) => {
  const error = refused('AdeTaskService.ImportPlaybook#badext');
  const { window: page, control } = await openWorkflows(relaunch, [
    withPlaybooks,
    { channel: IPC.adeTaskImportPlaybook, error },
  ]);
  await page.locator(t('ade-wf-import')).click();
  await page.locator(t('ade-wf-import-path')).fill('/tmp/notes.txt');
  await page.locator(t('ade-wf-import-go')).click();
  await expect.poll(() => calls(control, IPC.adeTaskImportPlaybook)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskImportPlaybook)[0]?.args).toEqual({ path: '/tmp/notes.txt' });
  await expect(page.locator(t('ade-wf-error'))).toContainText(error.message);
});

test('+ New creates a playbook and opens it in the markdown editor', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, [withPlaybooks]);
  await page.locator(t('ade-wf-new')).click();
  await expect.poll(() => calls(control, IPC.adeTaskNewPlaybook)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskNewPlaybook)[0]?.args).toEqual({ name: 'New playbook' });
  await expect(page.locator(t('ade-wf-md'))).toBeVisible();
});

test('markdown editor: Select All, Undo, Redo and Cmd+S run inside Monaco', async ({
  relaunch,
}) => {
  const { window: page, control } = await openWorkflows(relaunch, [withPlaybooks]);
  await page.locator(row('alpha.md')).click();
  const area = page.locator(t('ade-wf-md'));
  await expect.poll(() => codeEditorText(area)).not.toBe('');
  const before = await codeEditorText(area);
  const typed = 'replaced';
  await area.locator('.view-lines').click();
  await page.keyboard.press('Meta+a');
  await page.keyboard.insertText(typed);
  await expect.poll(() => codeEditorText(area)).toBe(typed);
  await page.keyboard.press('Meta+z');
  await expect.poll(() => codeEditorText(area)).toBe(before);
  await page.keyboard.press('Meta+Shift+z');
  await expect.poll(() => codeEditorText(area)).toBe(typed);
  await page.keyboard.press('Meta+s');
  await expect.poll(() => calls(control, IPC.adeTaskSavePlaybook)).toHaveLength(1);
});
