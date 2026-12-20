import { expect, test } from './fixtures';
import { boardWith, idOf, openTaskByRoute } from './support/taskRoute';

// Frontend half of adeflow TestReviewTaskLikeTask and TestTaskKindMoves: the phone shows a task's
// kind as a chip and treats a review task like any task. Kind changes stay on the desktop.

const t = (id: string) => `[data-testid="${id}"]`;
const FIX = 'Fix login';

function boardOfKind(kind: 'review' | 'parked') {
  const b = boardWith(FIX, 'off');
  Object.assign(b.tasks.find((x) => x.id === idOf(FIX)) ?? {}, { kind, owner: 'Sara' });
  return b;
}

test.beforeEach(async ({ server, app: _app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: true };
});

test('a parked task shows the No git tracking chip', async ({ page, server, app }) => {
  server.state.replies.board = boardOfKind('parked');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${t('task-head')} ${t('ade-task-status')}`)).toHaveText(
    'No git tracking',
  );
});

test('a review task shows its badge, shelf actions, done and Start', async ({
  page,
  server,
  app,
}) => {
  server.state.replies.board = boardOfKind('review');
  await app();
  await openTaskByRoute(page, server.url, FIX);
  await expect(page.locator(`${t('task-head')} ${t('task-kind')}`)).toHaveText('Review');
  await expect(page.locator(t('task-done'))).toBeVisible();
  // The fixture task sits on Later, so only Backlog is offered.
  await expect(page.locator(t('task-shelve-backlog'))).toHaveCount(1);
  await expect(page.locator(`${t('task-head')} ${t('task-orchestrator-start')}`)).toBeVisible();
});
