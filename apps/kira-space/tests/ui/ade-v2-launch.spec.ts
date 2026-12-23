import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { adeFixture, openBranchRow, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// Branch start launches.

interface SessionFx {
  id: string;
  branchId: string;
}

/** The sessions snapshot without the given session ids and without any session of `branches`. */
function sessionsWithout(ids: string[], branches: string[] = []) {
  const fx = adeFixture<{ sessions: SessionFx[] }>('sessions');
  return {
    ...fx,
    sessions: fx.sessions.filter((s) => !ids.includes(s.id) && !branches.includes(s.branchId)),
  };
}

async function editedSend(page: UiPage, text: string): Promise<void> {
  await page.locator(t('ade-dialog-message')).fill(text);
  await page.locator(t('ade-dialog-send')).click();
}

test('▶ Start launches the branch with the default and with an edited message', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.adeTaskSessions, response: sessionsWithout([], ['b_authui']) },
  ]);
  const branch = await openBranchRow(page, 'T_auth', 'b_authui');
  await branch.locator(t('ade-start')).click();
  await page.locator(t('ade-dialog-send')).click();
  await expect.poll(() => calls(control, IPC.adeTaskStartBranch)).toHaveLength(1);
  expect(calls(control, IPC.adeTaskStartBranch)[0]?.args).toEqual({
    branchId: 'b_authui',
    message: '',
  });
  await page.locator(t('ade-panel-tab-main')).click();
  await page
    .locator(`${t('ade-task-branch')}[data-branch-id="b_authui"]`)
    .locator(t('ade-start'))
    .click();
  await editedSend(page, 'Start with the tests.');
  await expect.poll(() => calls(control, IPC.adeTaskStartBranch)).toHaveLength(2);
  expect(calls(control, IPC.adeTaskStartBranch)[1]?.args).toEqual({
    branchId: 'b_authui',
    message: 'Start with the tests.',
  });
});
