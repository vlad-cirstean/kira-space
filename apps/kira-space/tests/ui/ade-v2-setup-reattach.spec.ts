import { expect, test } from './fixtures';
import { adeBoard, openPlan, openSetup, setupLog } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// UI half of adeflow TestSetupSurvivesUpdate: a prepare script that outlived an app update shows
// the output stored before and after it, secret masked. Contract setup-reattach.

const t = (id: string) => `[data-testid="${id}"]`;

test('contract: a followed prepare script shows its whole output with the secret masked', async ({
  relaunch,
}) => {
  const lines = contract<string[]>('setup-reattach', 'AdeTaskService.ReadLog#setup-ready');
  const board = adeBoard((b) => {
    const row = b.branches.find((x) => x.id === 'b_searchui');
    if (row) row.setup = { state: 'running', startedAt: 1790067000000 };
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
    { channel: IPC.adeTaskReadLog, response: setupLog(lines, 'stdout') },
  ]);
  await openSetup(page);
  const log = page.locator(t('ade-worktree-setup')).locator(t('ade-run-log'));
  await expect(log).toContainText('before');
  await expect(log).toContainText('after');
  await expect(log).toContainText('token=••••');
});
