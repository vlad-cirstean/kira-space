import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { openSetupLog } from './support/adeV2';
import { contract } from './support/contract';

// UI half of adeflow TestSetupSurvivesUpdate: a prepare script that outlived an app update shows
// the output stored before and after it, secret masked. Contract setup-reattach.

test('contract: a followed prepare script shows its whole output with the secret masked', async ({
  relaunch,
}) => {
  const lines = contract<string[]>('setup-reattach', 'AdeTaskService.ReadLog#setup-ready');
  const log = await openSetupLog(relaunch, 'running', lines);
  await expect(log).toContainText('before');
  await expect(log).toContainText('after');
  await expect(log).toContainText('token=••••');
});
