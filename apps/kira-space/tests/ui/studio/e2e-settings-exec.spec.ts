import { expect } from '@workbench/testing/ui/driver/expect';
import { defaultSettings } from '../../support/appConstants';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { execBase, openExecPane } from './support/execPane';

// Contract e2e-settings-exec. Backend half: dbmcpflow TestE2ESettingsExec.

const SC = 'e2e-settings-exec';
const patch = (key: string) => contract<unknown>(SC, `args:SettingsService.Set#${key}`);
const tools = contract<unknown>('dbmcp-exec', 'cliList');
const review = (read: boolean) => ({ curl: { read, write: false, destructive: false } });

test('contract: the review and exec switches send the patches the flow applies', async ({
  relaunch,
}) => {
  const reply = (over: object) => ({
    ...defaultSettings,
    dbMcp: { ...execBase, ...over },
  });
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.settingsGetAll, response: reply({}) },
      { channel: IPC.dbMcpExecTools, response: tools },
      {
        channel: IPC.settingsSet,
        args: patch('reviewOn'),
        response: reply({ execReview: review(true) }),
      },
      {
        channel: IPC.settingsSet,
        args: patch('reviewOff'),
        response: reply({ execReview: review(false) }),
      },
      {
        channel: IPC.settingsSet,
        args: patch('toolOff'),
        response: reply({ execTool: false }),
      },
    ],
  });
  await openExecPane(page);
  const read = page.locator('[data-testid="settings-exec-review-curl-read"]');
  const sent = () =>
    control
      .log()
      .filter((e) => e.channel === IPC.settingsSet)
      .map((e) => e.args);

  // Git output is never held: its section shows no review switch.
  await expect(page.locator('[data-testid^="settings-exec-review-git-"]')).toHaveCount(0);
  await read.click();
  await expect(read).toBeChecked();
  await read.click();
  await expect(read).not.toBeChecked();
  await page.click('[data-testid="settings-section-Studio MCP"]');
  const exec = page.locator('[data-testid="settings-db-mcp-exec"]');
  await exec.click();
  await expect(exec).not.toBeChecked();
  await expect.poll(sent).toEqual([patch('reviewOn'), patch('reviewOff'), patch('toolOff')]);
});
