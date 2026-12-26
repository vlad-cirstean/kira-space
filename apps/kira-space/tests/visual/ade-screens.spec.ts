// ADE screens no other look state draws, fed by the UI specs' contracts. No committed picture.
import { expect, look, test } from '../ui/fixtures';
import { openWorkflows } from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';

test('ade workflows list', async ({ relaunch }) => {
  const listing = contract('ade-playbooks', 'AdeTaskService.Workflows#playbooks');
  const { window: page } = await openWorkflows(relaunch, [
    { channel: IPC.adeTaskWorkflows, response: listing },
  ]);
  await expect(page.locator('[data-testid="ade-wf-row"]')).toHaveCount(3);
  await look(page, 'ade-workflows.png', { picture: false });
});
