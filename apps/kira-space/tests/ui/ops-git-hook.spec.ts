import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { contract } from './support/contract';
import { unmaskedOps } from './support/dbOps';
import { IPC } from './support/ipcChannels';
import type { ControlSnapshot } from './support/types';

// A repo hook that blocks `git push` over MCP exec shows as a failed Operations row with the
// hook's own text. Backend half: adeflow TestGitExecHookLoginPath.

test('contract: a blocked git push lists as failed with the hook text', async ({ relaunch }) => {
  const ops = unmaskedOps(
    contract<Record<string, unknown>[]>('git-exec-hook', 'OpsService.Recent#hookFailed'),
  );
  const CONTROL: ControlSnapshot[] = [{ channel: IPC.opsRecent, response: ops }];
  const { window } = await relaunch({ control: CONTROL });
  await window.click('[data-testid="toggle-operations-panel"]');

  const row = window.locator('[data-testid="op-row"]');
  await expect(row).toHaveCount(1);
  await expect(row).toHaveAttribute('data-status', 'error');
  await expect(row).toContainText('command exited non-zero');
  await row.click();
  await expect(window.locator('[data-testid="op-detail-error"]')).toContainText(
    'pre-push blocked by hooktool',
  );
  await expect(window.locator('[data-testid="op-detail-stderr"]')).toContainText(
    'pre-push blocked by hooktool',
  );
});
