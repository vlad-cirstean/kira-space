import { expect, test } from './fixtures';
import { type AdeBoardFx, adeBoardRow, openBranchPanel, openPlan } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// A rebase moves a row's base with no tool call: the panel names the new base and marks it as
// followed, and a base back on main shows no mark. Contract ade-passive-base; backend half:
// flows/adeflow passivebase_test.go (TestPassiveBase).

const SCENARIO = 'ade-passive-base';
const TASK = 'T_cart';
const ROW = 'b_cart';
const TIP = 'c0ffee0000000000000000000000000000000000';
const t = (id: string) => `[data-testid="${id}"]`;

interface Fx extends Record<string, unknown> {
  name: string;
  base: string;
  baseInferred?: boolean;
}

function boardWith(key: 'rebased' | 'onMain'): AdeBoardFx {
  const [fx] = contract<Fx[]>(SCENARIO, `AdeTaskService.Board#${key}`);
  if (!fx) throw new Error('contract has no row');
  return adeBoardRow(ROW, (cur) => ({
    ...cur,
    name: fx.name,
    base: fx.base,
    baseBranchId: '',
    basePendingFrom: '',
    baseInferred: fx.baseInferred,
    tip: TIP,
  }));
}

test('contract: a branch rebased onto another row names it as its inferred base', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('rebased') },
  ]);
  await openBranchPanel(page, TASK, ROW);
  await expect(page.locator(t('ade-panel-facts'))).toContainText('base feat/parent');
  await expect(page.locator(t('ade-panel-base-inferred'))).toBeVisible();
});

test('contract: a branch rebased back onto main shows no inferred mark', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: boardWith('onMain') },
  ]);
  await openBranchPanel(page, TASK, ROW);
  await expect(page.locator(t('ade-panel-facts'))).toContainText('base main');
  await expect(page.locator(t('ade-panel-base-inferred'))).toHaveCount(0);
});
