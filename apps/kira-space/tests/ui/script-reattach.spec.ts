import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// UI half of termflow TestScriptSurvivesUpdate: a script tab whose run outlived an app update
// claims the held terminal and shows its output; with nothing waiting it opens as before.
// Contract script-reattach.

const claim = contract<{ data: string; end: number }>('script-reattach', 'TerminalService.Claim');

const SCRIPT = {
  id: 'script-1',
  kind: 'script',
  params: [],
  smart: null,
  schedule: null,
  savedSecrets: [],
  name: 'Serve',
  command: 'echo before',
  workingDir: '',
  dirMode: 'kira',
  useAdeDir: false,
  color: 'none',
  collection: '',
  sortOrder: 0,
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
};

const base = [
  { channel: IPC.windowsEnsure, response: { mode: 'automations' } },
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
  {
    channel: IPC.scriptRunsResolveDir,
    response: {
      path: '/kira/automations/script-1',
      mode: 'kira',
      base: '/kira',
      blocker: '',
      branch: '',
      pending: false,
    },
  },
  { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
];

const play = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page.locator(`[data-testid="script-${SCRIPT.id}"] [data-testid="script-play"]`).click();

test('contract: a script tab claims its running terminal and shows the held output', async ({
  relaunch,
}) => {
  const { window: page, control } = await relaunch({
    control: [...base, { channel: IPC.terminalClaim, response: claim }],
  });
  await play(page);
  await expect.poll(() => calls(control, IPC.terminalClaim)).toHaveLength(1);
  await expect(page.locator(part('terminal-rows'))).toContainText('before');
  expect(calls(control, IPC.terminalOpen)).toHaveLength(0);
});

test('a refused claim opens the script as usual', async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: [
      ...base,
      {
        channel: IPC.terminalClaim,
        error: { code: 'E_CONTRACT', message: 'terminal is not waiting for a window' },
      },
    ],
  });
  await play(page);
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);
  expect(calls(control, IPC.terminalClaim)).toHaveLength(1);
});
