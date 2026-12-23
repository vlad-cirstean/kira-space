import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { openActivity, openPlan } from './support/adeV2';
import { t } from './support/capture';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-details-watch; backend half: flows/adeflow TestDetailsWatch (detailswatch_test.go).

const TASK = 'T_alerts';
const SCENARIO = 'ade-details-watch';

interface ChainFx {
  id: string;
  taskId: string;
  body: string;
  source: string;
  state: string;
}

const applied = (): ChainFx[] =>
  contract<{ handovers: ChainFx[] }>(SCENARIO, 'AdeTaskService.Handovers#applied').handovers.map(
    (h, i) => ({ ...h, id: `h_${i}`, taskId: TASK }),
  );

test('contract: the newest note and the draft show the applied text', async ({ relaunch }) => {
  const entries = applied();
  const newest = entries.find((h) => h.state === 'note' && h.body === 'Newer note, edited.');
  if (!newest) throw new Error('contract has no applied note');
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskHandovers, response: { handovers: entries } },
  ]);
  await openActivity(page, TASK);
  const chain = page.locator(`${t('ade-task-chain')} [data-author]`);
  await expect(chain.filter({ hasText: newest.body })).toHaveCount(1);
  await expect(chain.filter({ hasText: 'Draft v1.' })).toHaveCount(1);
});
