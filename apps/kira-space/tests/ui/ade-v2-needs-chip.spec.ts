import { expect, style, test } from './fixtures';
import {
  adeBoard,
  adeCard,
  emitAgentEvent,
  emitAgentSessions,
  openBranchRow,
  openPlan,
  openTask,
  revealHead,
  revealRow,
} from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';

// A question lights the card's sessions indicator, which opens the task's sessions. Cards and
// branch rows carry no `!` badge and no wait chip.

const glyph = (id: string) => `${adeCard(id)} ${t('ade-card-sessions')}`;

async function waiting(page: Parameters<typeof emitAgentSessions>[0]): Promise<void> {
  await emitAgentSessions(page, ['term-9ab0']);
  await emitAgentEvent(page, 'term-9ab0', 'Notification');
}

test('a question lights the sessions indicator, which opens the sessions', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await waiting(page);
  await expect(page.locator(glyph('T_auth'))).toHaveAttribute('data-sessions', 'input');
  await page.locator(glyph('T_auth')).click();
  await expect(page.locator(`${t('ade-panel')} ${t('ade-sessions-menu-trigger')}`)).toBeVisible();
});

test('no ! badge and no chip on a card, a branch row or the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await waiting(page);
  await expect(page.locator(glyph('T_auth'))).toHaveAttribute('data-sessions', 'input');
  await openTask(page, 'T_auth');
  await expect(page.locator(t('ade-attention'))).toHaveCount(0);
  await expect(page.locator(`${adeCard('T_auth')} ${t('ade-task-status')}`)).toHaveCount(0);
  await expect(page.locator(`${t('ade-task')} ${t('ade-task-status')}`)).toHaveCount(0);
});

test('a branch row has no op chip, no Abort rebase and no See error', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const auth = b.branches.find((br) => br.id === 'b_auth');
    Object.assign(auth ?? {}, { base: 'develop', basePendingFrom: 'main', rebaseInProgress: true });
    (b.pairs as unknown[]).push({
      a: 'b_authui',
      b: 'b_sara',
      shared: ['src/payments/client.ts'],
      conflicts: ['src/payments/client.ts'],
    });
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  const auth = page.locator(`${t('ade-branch-row')}[data-branch-id="b_auth"]`);
  await expect(auth.locator(t('ade-tag'))).toHaveAttribute('data-kind', 'rebasePending');
  await auth.hover();
  await expect(auth.locator(t('ade-rebase')).first()).toBeVisible();
  await expect(auth.locator(t('ade-abort-rebase'))).toHaveCount(0);
  await expect(page.locator(t('ade-see-error'))).toHaveCount(0);
  await expect(page.locator(t('ade-op-status'))).toHaveCount(0);
  await expect(
    page.locator(`${t('ade-branch-row')}[data-branch-id="b_authui"] ${t('ade-queue-after')}`),
  ).toBeVisible();
  const row = await openBranchRow(page, 'T_auth', 'b_auth');
  await row.click({ button: 'right' });
  await expect(page.locator(t('menu-item-ade-fix-abort-rebase'))).toHaveCount(0);
});

test('the card head and task menu leave Review code and Change base to the branch', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch);
  await revealHead(page, 'T_auth', 'ade-card-add');
  await expect(page.locator(`${adeCard('T_auth')} ${t('ade-card-change-base')}`)).toHaveCount(0);
  await expect(page.locator(`${adeCard('T_auth')} ${t('ade-card-review')}`)).toHaveCount(0);
  await page.locator(adeCard('T_auth')).click({ button: 'right', position: { x: 60, y: 30 } });
  await expect(page.locator(t('context-menu'))).toBeVisible();
  await expect(page.locator(t('menu-item-ade-task-review'))).toHaveCount(0);
  await expect(page.locator(t('menu-item-ade-task-change-base'))).toHaveCount(0);
  await page.keyboard.press('Escape');
  await revealRow(page, 'b_auth', 'board', 'ade-branch-review');
  await page.locator(`${t('ade-branch-row')}[data-branch-id="b_auth"]`).click({ button: 'right' });
  await expect(page.locator(t('menu-item-ade-review-code'))).toBeVisible();
  await expect(page.locator(t('menu-item-ade-fix-change-base'))).toBeVisible();
});

test('a merged task carries no tag, a done task keeps Done, neither dims', async ({ relaunch }) => {
  const board = adeBoard((b) => {
    const dep = b.branches.find((br) => br.id === 'b_deps');
    Object.assign(dep ?? {}, { mergedIntoMain: true });
    const done = b.tasks.find((x) => x.id === 'T_auth');
    Object.assign(done ?? {}, { done: true });
  });
  const { window: page } = await openPlan(relaunch, [
    { channel: IPC.adeTaskBoard, response: board },
  ]);
  const merged = page.locator(adeCard('T_deps'));
  await merged.scrollIntoViewIfNeeded();
  await expect(merged).toBeVisible();
  await expect(merged.locator(`${t('ade-card-head')} ${t('ade-tag')}`)).toHaveCount(0);
  const done = page.locator(adeCard('T_auth'));
  await expect(
    done.locator(`${t('ade-card-head')} ${t('ade-tag')}[data-kind="done"]`),
  ).toHaveAccessibleName('Done');
  for (const card of [merged, done]) {
    expect(await style(card, 'opacity')).toBe('1');
    expect(await style(card.locator(t('ade-card-title')), 'opacity')).toBe('1');
  }
});
