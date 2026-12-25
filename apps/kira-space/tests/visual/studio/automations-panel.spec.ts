import { expect, look, studioTest as test } from '../../ui/fixtures';
import { modeTab } from '../../ui/studio/support/apiMode';
import { customScript } from '../../ui/studio/support/scriptFixture';
import { IPC } from '../../ui/support/ipcChannels';
import { settleFonts } from './support/settle';

// The Runs panel and the run dialog, compared with GPUI only.

const SCRIPT = customScript({ id: 'rec-1', name: 'Nightly build' });
const PREVIEW = {
  kind: 'script',
  missing: [],
  blocker: '',
  body: SCRIPT.command,
  prompt: [],
  suffix: '',
  env: [],
  command: 'make build',
  model: '',
  maxBudgetUsd: 0,
  timeout: '30m',
  tools: [],
  allowedTools: [],
  mcpServers: [],
  hash: 'h1',
  needs: { tasks: [], branches: [] },
  ade: null,
  secretIssue: '',
  envSkipped: [],
  envSecret: false,
};
const DIR = {
  path: '/kira/automations/rec-1',
  mode: 'kira',
  base: '/kira',
  blocker: '',
  branch: '',
  pending: false,
};

test('runs panel and run dialog', async ({ relaunch }) => {
  const { window } = await relaunch({
    control: [
      { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
      { channel: IPC.scriptRunsList, response: [] },
      { channel: IPC.scriptRunsResolveDir, response: DIR },
      { channel: IPC.scriptRunsPreview, response: { ...PREVIEW, dir: DIR } },
    ],
  });
  await window.setViewportSize({ width: 1400, height: 900 });
  await modeTab(window, 'automations').click();
  await expect(window.locator('[data-testid="script-rec-1"]')).toBeVisible();
  await settleFonts(window);
  await look(window.locator('[data-testid="automations-panel"]'), 'runs-panel.png', {
    picture: false,
  });
  await window.locator('[data-testid="script-rec-1"] [data-testid="script-play"]').click();
  await expect(window.locator('[data-testid="run-dialog"]')).toBeVisible();
  await look(window.locator('[data-testid="run-dialog"]'), 'run-dialog.png', { picture: false });
});
