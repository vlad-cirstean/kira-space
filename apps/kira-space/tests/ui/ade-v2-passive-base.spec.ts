import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { type AdeBoardFx, contractBoardRow, openBranchTip, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// A rebase moves a row's base with no tool call: the row tip names the new base and marks it as
// followed, and a base back on main shows no mark. Contract ade-passive-base; backend half:
// flows/adeflow passivebase_test.go (TestPassiveBase).

const SCENARIO = 'ade-passive-base';
const TASK = 'T_cart';
const ROW = 'b_cart';
const TIP = 'c0ffee0000000000000000000000000000000000';

const boardWith = (key: 'rebased' | 'onMain'): AdeBoardFx =>
  contractBoardRow(SCENARIO, key, ROW, TIP);

test('contract: a branch rebased onto another row names it as its inferred base', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased') },
  ]);
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip).toContainText('feat/parent');
  await expect(tip.locator(t('ade-branch-tip-base-inferred'))).toBeVisible();
});

test('contract: a branch rebased back onto main shows no inferred mark', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('onMain') },
  ]);
  const tip = await openBranchTip(page, TASK, ROW);
  await expect(tip).toContainText('main');
  await expect(tip.locator(t('ade-branch-tip-base-inferred'))).toHaveCount(0);
});
