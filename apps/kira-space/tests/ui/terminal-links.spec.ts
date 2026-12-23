import { registerTerminalLinkScenarios } from '@workbench/testing/ui/scenarios/terminalLinks';
import { expect, part, settle, test, webEval } from './fixtures';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';
import { openRepoTerminal, repoTerminalControl, TERMINAL_REPO } from './support/repoTerminal';

// Cmd/Ctrl-click opens a terminal link. Backend half: appflow TestTerminalLinkOpen.

registerTerminalLinkScenarios(
  { test, contract, ipc: IPC },
  {
    extraBase: [{ channel: IPC.codeWorkspaceListRepos, response: [TERMINAL_REPO] }],
    openTerminal: openRepoTerminal,
  },
);

// The pty hears a size only when the grid changed: a container wobble with the same cols and rows
// sends nothing.
test('container resizes that keep the grid send no resize; a real change sends one', {
  tag: '@web',
}, async ({ relaunch }) => {
  const { window: page, control } = await relaunch({
    control: repoTerminalControl({ channel: IPC.terminalResize, response: null }),
  });
  await openRepoTerminal(page);
  const host = page.locator('[data-testid="repo-terminal-host"]');
  await expect(host.locator(part('terminal-rows'))).toBeVisible();
  await expect.poll(() => calls(control, IPC.terminalOpen)).toHaveLength(1);

  await webEval(host, async (el) => {
    const frame = () => new Promise<void>((r) => requestAnimationFrame(() => r()));
    for (let i = 0; i < 6; i++) {
      el.style.paddingRight = i % 2 === 0 ? '1px' : '0px';
      await frame();
    }
    el.style.paddingRight = '';
  });
  await settle(page, 'a resize from the padding jitter would be sent within the debounce', 400);
  expect(calls(control, IPC.terminalResize)).toHaveLength(0);

  await webEval(host, (el) => {
    el.style.marginRight = '300px';
  });
  await expect.poll(() => calls(control, IPC.terminalResize)).toHaveLength(1);
  await settle(
    page,
    'a second resize for the one width change would be sent within the debounce',
    400,
  );
  expect(calls(control, IPC.terminalResize)).toHaveLength(1);
});
