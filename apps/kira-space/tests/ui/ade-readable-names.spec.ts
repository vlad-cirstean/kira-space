import { expect, test } from './fixtures';
import { openWorkflows } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// The payloads come from the Go flow test (contract ade-readable-names).

const t = (id: string) => `[data-testid="${id}"]`;

interface Listing {
  steps: { fileName: string; hash: string }[];
  workflows: { fileName: string }[];
  [key: string]: unknown;
}
const before = contract<Listing>('ade-readable-names', 'AdeTaskService.Workflows#before');
const renamedList = contract<Listing>('ade-readable-names', 'AdeTaskService.Workflows#renamed');
const renamedStep = contract<{ fileName: string }>(
  'ade-readable-names',
  'AdeTaskService.SaveStep#renamed',
);
test('saving a step under a new name follows the renamed file', async ({ relaunch }) => {
  const { window: page, control } = await openWorkflows(relaunch, [
    { channel: IPC.adeTaskWorkflows, response: before },
    { channel: IPC.adeTaskSaveStep, response: renamedStep },
  ]);
  await page.locator(t('ade-wf-tab-steps')).click();
  await page.locator(`${t('ade-step-row')}[data-file="new-step.yaml"]`).click();
  await expect(
    page.locator(`${t('ade-step-row')}[data-file="new-step.yaml"][data-selected]`),
  ).toHaveCount(1);
  await page.locator(t('ade-wf-step-name')).fill('Lint repo');
  control.respond(IPC.adeTaskWorkflows, renamedList);
  await page.locator(t('ade-wf-save')).click();
  await expect.poll(() => calls(control, IPC.adeTaskSaveStep)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskSaveStep)[0]?.args).toMatchObject({
    fileName: 'new-step.yaml',
    step: { id: 'new-step', name: 'Lint repo' },
  });
  await expect(
    page.locator(`${t('ade-step-row')}[data-file="lint-repo.yaml"][data-selected]`),
  ).toHaveCount(1);
  await expect(page.locator(t('ade-wf-step-name'))).toHaveValue('Lint repo');
  await expect(
    page.locator(`${t('ade-step-row')}[data-file="lint-repo.yaml"] ${t('ade-step-row-name')}`),
  ).toHaveText('Lint repo');
});
