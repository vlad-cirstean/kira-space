import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { test } from './fixtures';
import { adeBoardSnapshot, adeFixture, openPlan, openSessions } from './support/adeV2';
import { contract } from './support/contract';
import { calls } from './support/ipcCalls';
import { IPC } from './support/ipcChannels';

// UI half of adeflow TestAgentSurvivesRestart: a running agent no window holds (reattached after a
// restart) is claimed by the Sessions tab; the held output replays and keys reach the agent.
// Contract agent-claim.

const t = (id: string) => `[data-testid="${id}"]`;
const claim = contract<{ data: string; end: number }>('agent-claim', 'TerminalService.Claim');

// The task's selected session is b1c2; a reattached agent has a terminal id no window holds.
const reattached = {
  channel: IPC.adeTaskSessions,
  response: (() => {
    const fx = adeFixture<{ sessions: { id: string; terminalId: string }[] }>('sessions');
    return {
      sessions: fx.sessions.map((x) => (x.id === 'b1c2' ? { ...x, terminalId: 'term-b1c2' } : x)),
    };
  })(),
};

test('contract: a reattached agent is claimed, replays what it held and takes input', async ({
  relaunch,
}) => {
  const { window: page, control } = await openPlan(relaunch, [
    { channel: IPC.terminalClaim, response: claim },
    { channel: IPC.terminalWrite, response: null },
    reattached,
  ]);
  await openSessions(page, 'T_bill');
  await expect.poll(() => calls(control, IPC.terminalClaim)).toHaveLength(1);
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await expect(page.locator(t('ade-tui-show'))).toHaveCount(0);
  await expect(page.locator(part('terminal-rows'))).toContainText('held-input');

  await page.locator(part('terminal-input')).focus();
  await page.keyboard.type('x');
  await expect
    .poll(() => calls(control, IPC.terminalWrite).map((c) => (c.args as { data?: string }).data))
    .toEqual([Buffer.from('x').toString('base64')]);
});

test('a terminal another window owns refuses the claim and keeps Show', async ({ relaunch }) => {
  const { window: page, control } = await openPlan(relaunch, [
    {
      channel: IPC.terminalClaim,
      error: { code: 'E_CONTRACT', message: 'terminal is not waiting for a window' },
    },
    reattached,
  ]);
  await openSessions(page, 'T_bill');
  await expect.poll(() => calls(control, IPC.terminalClaim)).toHaveLength(1);
  await expect(page.locator(t('ade-tui-show'))).toBeVisible();
  await expect(page.locator(t('repo-terminal-host'))).toHaveCount(0);
});

test('a host agent is claimed the same way', async ({ relaunch }) => {
  const hosted = adeBoardSnapshot((b) => {
    const task = b.tasks.find((x) => x.id === 'T_bill');
    if (task) task.hostId = 'h1';
  });
  const { window: page, control } = await openPlan(relaunch, [
    hosted,
    { channel: IPC.hostsList, response: [{ id: 'h1', name: 'box', state: 'connected' }] },
    { channel: IPC.terminalClaim, response: claim },
    reattached,
  ]);
  await openSessions(page, 'T_bill');
  await expect.poll(() => calls(control, IPC.terminalClaim)).toHaveLength(1);
  await expect(page.locator(t('repo-terminal-host'))).toBeVisible();
  await expect(page.locator(t('host-offline-banner'))).toHaveCount(0);
  await expect(page.locator(part('terminal-rows'))).toContainText('held-input');
});
