import type { Page } from '@playwright/test';
import { codeEditorText, replaceCodeEditorText } from '@workbench/testing/ui/codeEditor';
import { expect, test } from './fixtures';
import { openWorkflows } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// The step library: Workflows page tabs, Steps tab, library steps in the editor. Payloads from
// contract ade-step-library.

const t = (id: string) => `[data-testid="${id}"]`;

interface LibStep {
  id: string;
  name: string;
  timeout: string;
  prompt: string;
  promptExtra?: string;
  use?: string;
  results: { id: string; next: string }[];
}
interface Listing {
  steps: { fileName: string; hash: string; usedBy: string[]; step: LibStep }[];
  workflows: { fileName: string; workflow: { steps: LibStep[] } }[];
  [key: string]: unknown;
}

const listing = contract<Listing>('ade-step-library', 'AdeTaskService.Workflows#steps');
const withLibrary: ControlSnapshot[] = [{ channel: IPC.adeTaskWorkflows, response: listing }];
const unused: ControlSnapshot[] = [
  {
    channel: IPC.adeTaskWorkflows,
    response: { ...listing, steps: listing.steps.map((s) => ({ ...s, usedBy: [] })) },
  },
];

async function openSteps(page: Page): Promise<void> {
  await page.locator(t('ade-wf-tab-steps')).click();
  await page.locator(t('ade-steps-tab')).waitFor();
}

test('the tabs read Statuses, Steps, Workflows; Workflows opens first and a switch asks about unsaved edits', async ({
  relaunch,
}) => {
  const { window: page } = await openWorkflows(relaunch, withLibrary);
  await expect(page.locator(`${t('ade-wf-tabs')} button`)).toHaveText([
    'Statuses',
    'Steps',
    'Workflows',
  ]);
  await expect(page.locator(t('ade-wf-tab-workflows'))).toHaveAttribute('data-state', 'on');
  const area = page.locator(t('ade-wf-yaml'));
  const edited = `${await codeEditorText(area)}\n# note\n`;
  await replaceCodeEditorText(page, area, edited);
  await page.locator(t('ade-wf-tab-steps')).click();
  await expect(page.locator(t('confirm-dialog'))).toBeVisible();
  await page.locator(t('confirm-dialog-close')).click();
  await expect.poll(() => codeEditorText(area)).toBe(edited);
  await page.locator(t('ade-wf-tab-steps')).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect(page.locator(t('ade-steps-tab'))).toBeVisible();
  await page.locator(t('ade-wf-tab-statuses')).click();
  await expect(page.locator(t('ade-status-list'))).toBeVisible();
});

test('the Steps list shows each library step with its kind and users', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  const row = page.locator(t('ade-step-row'));
  await expect(row).toHaveCount(1);
  await expect(row.locator(t('ade-step-row-name'))).toHaveText('Implement');
  await expect(row.locator('[data-slot="badge"]')).toHaveText('Agent step');
  await expect(row.locator(t('ade-step-row-used'))).toHaveText('Used by 1 workflow');
});

test('a used step cannot be deleted and lists the workflows that use it', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  await expect(page.locator(t('ade-step-delete'))).toBeDisabled();
  await expect(page.locator(t('ade-step-used-by'))).toContainText('Library flow');
  expect(calls(control, IPC.adeTaskDeleteStep)).toHaveLength(0);
});

test('an unused step deletes after asking', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, unused);
  await openSteps(page);
  await page.locator(t('ade-step-delete')).click();
  await page.locator(t('confirm-dialog-confirm')).click();
  await expect.poll(() => calls(control, IPC.adeTaskDeleteStep)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskDeleteStep)[0]?.args).toEqual({ fileName: 'implement.yaml' });
});

test('the form saves the library step whole, with the file hash', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  await expect(page.locator(t('ade-wf-step-skip'))).toHaveCount(0);
  await page.locator(t('ade-wf-step-name')).fill('Implement v2');
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveStep)).toHaveLength(1);
  const args = calls(control, IPC.adeTaskSaveStep)[0]?.args as {
    fileName: string;
    baseHash: string;
    step: LibStep;
  };
  expect(args.fileName).toBe('implement.yaml');
  expect(args.baseHash).toBe(listing.steps[0]?.hash);
  expect(args.step).toMatchObject({ id: 'implement', name: 'Implement v2' });
});

test('library result routes offer next, end and stop only', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  const routes = page.locator(t('ade-wf-result-route'));
  await expect(routes.first().locator('option')).toHaveText(['Next step', 'End']);
  await expect(routes.nth(1).locator('option')).toHaveText(['Next step', 'End', 'Stop']);
});

test('YAML mode validates the text and saves it', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  await page.locator(t('ade-step-mode-yaml')).click();
  const area = page.locator(t('ade-step-yaml'));
  await expect(area).toBeVisible();
  await replaceCodeEditorText(page, area, `${await codeEditorText(area)}skip: true\n`);
  await expect(page.locator(t('ade-step-yaml-msg'))).toContainText(
    'skip is set in a workflow, not in a library step',
  );
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveStepYaml)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSaveStepYaml)[0]?.args).toMatchObject({
    fileName: 'implement.yaml',
    baseHash: listing.steps[0]?.hash,
  });
});

test('a valid step shows no config notice', async ({ relaunch }) => {
  const { window: page } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  await expect(page.locator(t('ade-step-editor'))).toBeVisible();
  await expect(page.locator(t('config-file-problem'))).toHaveCount(0);
  await page.locator(t('ade-step-mode-yaml')).click();
  await expect(page.locator(t('config-file-problem'))).toHaveCount(0);
});

test('a broken step file shows its problem in Form mode', async ({ relaunch }) => {
  const [first, ...rest] = listing.steps;
  const { window: page } = await openWorkflows(relaunch, [
    {
      channel: IPC.adeTaskWorkflows,
      response: {
        ...listing,
        steps: [{ ...first, error: { line: 3, message: 'prompt is required' } }, ...rest],
      },
    },
  ]);
  await openSteps(page);
  await expect(page.locator(t('config-file-problem'))).toContainText('Can’t be read');
  await page.locator(t('ade-step-mode-form')).click();
  await expect(page.locator(t('config-file-problem'))).toContainText('Can’t be read');
  await page.locator(t('config-file-problem-show-yaml')).click();
  await expect(page.locator(t('config-file-problem'))).toContainText('Can’t be read');
});

test('New step creates a library step of the picked kind', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, withLibrary);
  await openSteps(page);
  await page.locator(t('ade-step-new')).click();
  await page.locator(t('ade-step-new-script')).click();
  await expect.poll(() => calls(control, IPC.adeTaskNewStep)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskNewStep)[0]?.args).toEqual({
    name: 'Script step',
    kind: 'script',
    from: null,
  });
});
