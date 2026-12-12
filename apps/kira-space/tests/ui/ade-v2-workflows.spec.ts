import type { Page } from '@playwright/test';
import {
  codeEditorText,
  expectHighlighted,
  replaceCodeEditorText,
} from '@workbench/testing/ui/codeEditor';
import { expect, test } from './fixtures';
import { adeFixture, openWorkflows } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The Workflows page, old-engine YAML workflows: list and YAML editor. Playbooks have their own
// spec.

interface WorkflowsFx {
  dir: string;
  workflows: { fileName: string; workflow: unknown; error: unknown; usedBy: number }[];
}

const t = (id: string) => `[data-testid="${id}"]`;

async function openYaml(page: Page): Promise<void> {
  await expect(page.locator(t('ade-wf-yaml'))).toBeVisible();
  await expectHighlighted(page.locator(t('ade-wf-yaml')), 'yaml');
}

test('an empty folder shows the explanation', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskWorkflows,
      response: { dir: '~/.kira-space/config/workflows', workflows: [] },
    },
  ]);
  await expect(page.locator(t('ade-wf-empty'))).toContainText('No playbooks or workflows yet.');
});

test('the list shows each file with its steps and flags a broken one', async ({ relaunch }) => {
  const fx = adeFixture<WorkflowsFx>('workflows');
  const { window: page } = await openWorkflows(relaunch);
  await expect(page.locator(t('ade-wf-row'))).toHaveCount(fx.workflows.length);
  const first = page.locator(t('ade-wf-row')).first();
  await expect(first.locator(t('ade-wf-row-name'))).toContainText('Standard feature');
  await expect(first.locator(t('ade-wf-row-steps'))).toContainText(
    'Spec › Plan from spec › Implement',
  );
  await expect(first.locator(t('ade-wf-row-used'))).toContainText('Used by');
  await expect(page.locator(t('ade-wf-row-error'))).toHaveCount(1);
  await page.locator(t('ade-wf-row')).last().click();
  await expect(page.locator(t('ade-wf-yaml'))).toBeVisible();
});

async function openValidYaml(relaunch: Parameters<typeof openWorkflows>[0]) {
  const fx = adeFixture<WorkflowsFx>('workflows');
  const opened = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskValidateWorkflowYaml,
      response: { workflow: fx.workflows[0]?.workflow, error: null },
    },
  ]);
  await openYaml(opened.window);
  return {
    page: opened.window,
    control: opened.control,
    area: opened.window.locator(t('ade-wf-yaml')),
  };
}

test('YAML mode validates while typing and saves the text on Save', async ({ relaunch }) => {
  const { page, control, area } = await openValidYaml(relaunch);
  await replaceCodeEditorText(page, area, `${await codeEditorText(area)}\n# note\n`);
  await expect(page.locator(t('ade-wf-yaml-msg'))).toContainText(
    '✓ Valid, the form and the plan use this version',
  );
  expect(calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(0);
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSaveWorkflowYaml)[0]?.args).toMatchObject({
    fileName: 'standard.yaml',
  });
});

test('YAML editor: Select All, Undo, Redo and Cmd+S run inside Monaco', async ({ relaunch }) => {
  const { page, control, area } = await openValidYaml(relaunch);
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
  await page.keyboard.press('Meta+z');
  await expect.poll(() => codeEditorText(area)).toBe(before);
  await page.keyboard.press('Control+y');
  await expect.poll(() => codeEditorText(area)).toBe(typed);
  await page.keyboard.press('Meta+s');
  await expect.poll(() => calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(1);
});

test('a YAML save refused for a changed file offers Reload and Overwrite', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskSaveWorkflowYaml,
      error: JSON.parse(
        contract<string>('ade-workflow-stale', 'error:AdeTaskService.SaveWorkflowYaml#stale'),
      ),
    },
  ]);
  await openYaml(page);
  const area = page.locator(t('ade-wf-yaml'));
  await replaceCodeEditorText(page, area, `${await codeEditorText(area)}\n# note\n`);
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSaveWorkflowYaml)[0]?.args).toMatchObject({
    fileName: 'standard.yaml',
    baseHash: 'hash-standard.yaml',
  });
  await expect(page.locator(t('ade-wf-save-error'))).toContainText('The workflow changed');

  await page.locator(t('ade-wf-overwrite')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(2);

  await page.locator(t('ade-wf-reload')).click();
  await expect(page.locator(t('ade-wf-save-error'))).toHaveCount(0);
  await expect(page.locator(t('ade-wf-save'))).toBeDisabled();
});

test('an invalid YAML shows its line and keeps the last valid version', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskValidateWorkflowYaml,
      response: {
        workflow: null,
        error: { line: 7, message: 'kind must be agent, script, review or manual' },
      },
    },
  ]);
  await openYaml(page);
  await replaceCodeEditorText(page, page.locator(t('ade-wf-yaml')), 'id: x\n');
  await expect(page.locator(t('ade-wf-yaml-msg'))).toContainText(
    '✕ Line 7: kind must be agent, script, review or manual (the last valid version stays in use)',
  );
});

test('line 0 shows the message alone', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskValidateWorkflowYaml,
      response: {
        workflow: null,
        error: { line: 0, message: 'step 4: kind must be agent, script, review or manual' },
      },
    },
  ]);
  await openYaml(page);
  await replaceCodeEditorText(page, page.locator(t('ade-wf-yaml')), 'id: x\n');
  await expect(page.locator(t('ade-wf-yaml-msg'))).toContainText(
    '✕ step 4: kind must be agent, script, review or manual',
  );
  await expect(page.locator(t('ade-wf-yaml-msg'))).not.toContainText('✕ ✕');
});

test('contract: a YAML return to a manual step shows the parser error', async ({ relaunch }) => {
  const refused = contract<{ workflow: null; error: { line: number; message: string } }>(
    'ade-workflow-editor',
    'AdeTaskService.ValidateWorkflowYaml#return-to-manual',
  );
  expect(refused.workflow).toBeNull();
  expect(refused.error.message).toContain('cannot return to a manual or skipped step');
  const { window: page } = await openWorkflows(relaunch, [
    { channel: IPC.adeTaskValidateWorkflowYaml, response: refused },
  ]);
  await openYaml(page);
  await replaceCodeEditorText(page, page.locator(t('ade-wf-yaml')), 'id: x\n');
  await expect(page.locator(t('ade-wf-yaml-msg'))).toHaveText(
    `✕ Line ${refused.error.line}: ${refused.error.message} (the last valid version stays in use).`,
  );
});

test('Copy confirms the copy', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch);
  const copy = page.locator(t('ade-wf-copy'));
  await expect(copy).toHaveText('Copy');
  await copy.click();
  await expect(copy).toHaveText('Copied');
});

test('a valid workflow shows no config status, path or file actions', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch);
  await openYaml(page);
  for (const id of [
    'config-file-problem',
    'config-file-bar',
    'config-file-status',
    'config-file-path',
    'config-file-open',
    'config-file-reveal',
    'config-file-about',
  ]) {
    await expect(page.locator(t(id))).toHaveCount(0);
  }
});

test('a broken workflow file shows its problem and no Convert', async ({ relaunch }) => {
  const fx = adeFixture<WorkflowsFx>('workflows');
  const first = fx.workflows[0];
  const { window: page } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskWorkflows,
      response: {
        ...fx,
        workflows: [
          { ...first, error: { line: 7, message: 'kind must be agent, script, review or manual' } },
          ...fx.workflows.slice(1),
        ],
      },
    },
  ]);
  await expect(page.locator(t('config-file-problem'))).toContainText('Can’t be read');
  await expect(page.locator(t('ade-wf-convert'))).toBeDisabled();
});

test('leaving with unsaved edits asks first', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch);
  const area = page.locator(t('ade-wf-yaml'));
  await replaceCodeEditorText(page, area, `${await codeEditorText(area)}\n# note\n`);
  await page.locator(t('ade-tab-plan')).click();
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
  await page.locator(t('confirm-dialog-close')).click();
  await expect(page.locator(t('ade-workflows'))).toBeVisible();
  await page.locator(t('ade-tab-plan')).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(t('ade-plan'))).toBeVisible();
  expect(calls(control, IPC.adeTaskSaveWorkflowYaml)).toHaveLength(0);
});
