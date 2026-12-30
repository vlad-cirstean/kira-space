import { expect, test } from './fixtures';
import { adeFixture, openPlan, openSessionsMenu } from './support/adeV2';
import { contract } from './support/contract';
import { IPC } from './support/ipcChannels';

// Contract ade-ids. Backend half: adeflow TestAdeIDs.

const t = (id: string) => `[data-testid="${id}"]`;

interface SessionsFx {
  sessions: Record<string, unknown>[];
}

test('the contract board with UUID task keys renders', async ({ relaunch }) => {
  const board = contract<{ tasks: { id: string }[] }>('ade-ids', 'AdeTaskService.Board');
  expect(board.tasks.length).toBeGreaterThan(0);
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  await expect(page.locator(t('ade-plan'))).toBeVisible();
});

test('two v7 sessions sharing a timestamp head are told apart by name and number, never by id', async ({
  relaunch,
}) => {
  const base = adeFixture<SessionsFx>('sessions').sessions.find((s) => s.taskId === 'T_bill');
  const head = '0192f0a8-1b2c-7000-8000-';
  const sessions = ['00000000aaaa', '00000000bbbb'].map((tail) => ({
    ...base,
    id: head + tail,
    agentSessionId: head + tail,
    state: 'running',
  }));
  const page = await openSessionsMenu(relaunch, sessions);
  const rows = page.locator(`${t('ade-sessions-menu-popover')} ${t('ade-sessions-row')}`);
  await expect(rows).toHaveCount(2);
  await expect(rows.filter({ hasText: 'writer-api 2' })).toHaveCount(1);
  for (const row of [rows.nth(0), rows.nth(1)]) {
    await expect(row).toContainText('writer-api');
    await expect(row).not.toContainText(/0192|aaaa|bbbb/);
  }
});
