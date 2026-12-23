import { scriptRunSchema } from '@shared/domain/scriptRuns';
import { customScriptSchema } from '@shared/domain/scripts';
import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { contract } from './support/contract';
import { openRunLog } from './support/logSpecs';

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
  const { log: view } = await openRunLog(relaunch, script, done, log.chunks);
  await expect(view).toContainText('before');
  await expect(view).toContainText('after');
  await expect(view).toContainText('••••');
  await expect(view).not.toContainText('tok-3f9a1c');
});
