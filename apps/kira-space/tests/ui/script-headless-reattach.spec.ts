import { scriptRunSchema } from '@shared/domain/scriptRuns';
import { customScriptSchema } from '@shared/domain/scripts';
import { expect, test } from './fixtures';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// UI half of termflow TestHeadlessScriptSurvivesUpdate: a headless run that outlived an app update
// shows its whole log, secret masked, and its single end. Contract script-headless-reattach.

test('contract: a followed headless run shows its output across the update, secret masked', async ({
  relaunch,
}) => {
  const script = contract('automations', 'CustomScriptsService.Create#failed', {
    schema: customScriptSchema,
  });
  const done = {
    ...contract('script-headless-reattach', 'ScriptRunsService.Get#done', {
      schema: scriptRunSchema,
    }),
    id: 'run-headless',
    createdAt: 1_000,
    startedAt: 1_000,
    finishedAt: 4_000,
  };
  const log = contract<{ chunks: { text: string }[]; truncated: boolean }>(
    'script-headless-reattach',
    'ScriptRunsService.ReadLog',
  );
  const { window: page } = await relaunch({
    control: [
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [script] } },
      { channel: IPC.scriptRunsList, response: [done] },
      { channel: IPC.scriptRunsReadLog, response: log },
    ],
  });
  await page.locator('[data-testid="toggle-operations-panel"]').click();
  await page.locator('[data-op-id="run:run-headless"]').click({ button: 'right' });
  await page.locator('[data-testid="menu-item-open-run"]').click();
  const view = page.locator('[data-testid="script-run-view"] [data-testid="run-log"]');
  await expect(view).toContainText('before');
  await expect(view).toContainText('after');
  await expect(view).toContainText('••••');
  await expect(view).not.toContainText('tok-3f9a1c');
});
