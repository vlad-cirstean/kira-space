import { expect, test } from './fixtures';
import { adeBoard, emitRuns, logPage, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// UI half of adeflow TestScriptStepSurvivesUpdate: a script step that outlived an app update shows
// Running with its whole output, then Done. Contract ade-script-step-reattach.

const t = (id: string) => `[data-testid="${id}"]`;
const scenario = 'ade-script-step-reattach';
// Fixture run of step release on task T_cart; the contract's runs take its ids.
const fixtureRun = {
  id: 'r_T_cart_release_b_cart',
  taskId: 'T_cart',
  stepId: 'release',
  branchId: 'b_cart',
  startedAt: 1_790_037_600_000,
};

test('contract: a followed script step shows Running, its output once, then Done', async ({
  relaunch,
}) => {
  const running = contract<Record<string, unknown>>(scenario, 'AdeTaskService.Run#check-running');
  const done = contract<Record<string, unknown>>(scenario, 'AdeTaskService.Run#check-done');
  const lines = contract<string[]>(scenario, 'AdeTaskService.ReadLog#check-done');
  const board = adeBoard((b) => {
    const cart = b.tasks.find((x) => x.id === fixtureRun.taskId);
    if (cart)
      cart.runs = cart.runs.map((r) =>
        r.id === fixtureRun.id ? { ...r, ...running, ...fixtureRun, finishedAt: null } : r,
      );
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskReadLog, response: logPage('run', fixtureRun.id, lines, 'stdout') },
  ]);
  await page
    .locator(`[data-testid="ade-card"][data-task-id="${fixtureRun.taskId}"] ${t('ade-card-head')}`)
    .click();
  const line = page
    .locator(`${t('ade-step-block')}[data-step-id="${fixtureRun.stepId}"]`)
    .locator(`${t('ade-run-line')}[data-branch-id="${fixtureRun.branchId}"]`);
  await expect(line.locator(t('ade-run-status'))).toHaveText('Running');

  await line.locator(t('ade-run-log-toggle')).click();
  const log = page.locator(t('ade-run-log'));
  await expect(log).toContainText('before');
  await expect(log).toContainText('after');
  const text = await log.innerText();
  expect(text.match(/before/g)).toHaveLength(1);
  expect(text.match(/after/g)).toHaveLength(1);
  expect(text.indexOf('before')).toBeLessThan(text.indexOf('after'));

  await emitRuns(page, [{ ...done, ...fixtureRun, finishedAt: 1_790_037_700_000 }]);
  await expect(line.locator(t('ade-run-glyph'))).toHaveText('✓');
  await expect(line.locator(t('ade-run-status'))).toHaveText('Done');
});
