import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';
import { fixture } from './support/mockServer';

// Pull request glyphs on the Plan tab, against the committed change-requests fixture.

const t = (id: string) => `[data-testid="${id}"]`;

test.beforeEach(async ({ app, server }) => {
  server.state.auth = 'ok';
  await app();
});

test('a plan card shows each branch PR with its glyph and status lines', async ({ page }) => {
  await page.locator(t('tab-plan')).click();
  const hooks = page.locator(`${t('plan-task-pr')}[data-branch-id="b_hooks"]`);
  await expect(hooks).toContainText('#212 Outgoing webhooks');
  const glyph = hooks.locator('[data-pr-state]');
  await expect(glyph).toHaveAttribute('data-pr-state', 'open');
  await expect(glyph).toHaveAttribute('data-tone', 'purple');
  await expect(glyph).toHaveAttribute('data-checks', 'success');
  await expect(glyph).toHaveAttribute('data-review', 'approved');
  await expect(glyph).toHaveAttribute('data-auto-merge', 'true');
  await expect(hooks.locator('[data-part="checks"]')).toHaveText('Checks passed');
  await expect(hooks.locator('[data-part="review"]')).toHaveText('Approved');
  await expect(hooks.locator('[data-part="mergeable"]')).toHaveText('No conflicts');
  await expect(hooks.locator('[data-part="autoMerge"]')).toHaveText('Auto-merge on');
});

test('conflicts and changes requested tint the glyph red', async ({ page }) => {
  await page.locator(t('tab-plan')).click();
  const sara = page.locator(`${t('plan-task-pr')}[data-branch-id="b_sara"] [data-pr-state]`);
  await expect(sara).toHaveAttribute('data-tone', 'red');
  await expect(sara).toHaveAttribute('data-mergeable', 'conflicting');
  await expect(sara).toHaveAttribute('data-checks', 'failure');
});

test('a draft is grey and a merged PR shows no checks', async ({ page }) => {
  await page.locator(t('tab-plan')).click();
  const draft = page.locator(`${t('plan-task-pr')}[data-branch-id="b_authui"] [data-pr-state]`);
  await expect(draft).toHaveAttribute('data-pr-state', 'draft');
  await expect(draft).toHaveAttribute('data-tone', 'grey');
  const merged = page.locator(`${t('plan-task-pr')}[data-branch-id="b_cart"] [data-pr-state]`);
  await expect(merged).toHaveAttribute('data-pr-state', 'merged');
  await expect(merged).toHaveAttribute('data-tone', 'purple');
  await expect(merged).not.toHaveAttribute('data-checks', /.+/);
});

// Backend half: adeflow TestChangeRequestGlyphStatus, contract ade-pr-glyph (keyed by branch name).
test('contract: comment and review totals show as lines, a PR closed without merge says so', async ({
  page,
  server,
}) => {
  const board = fixture('board') as { branches: { id: string; name: string }[] };
  const byName = contract<{ branches: Record<string, unknown> }>(
    'ade-pr-glyph',
    'AdeTaskService.ChangeRequests',
  ).branches;
  const branches: Record<string, unknown> = {};
  for (const [name, cr] of Object.entries(byName)) {
    const id = board.branches.find((b) => b.name === name)?.id;
    if (id) branches[id] = cr;
  }
  server.state.replies.changeRequests = { ...(fixture('change-requests') as object), branches };
  await page.reload();
  await page.locator(t('tab-plan')).click();
  const bill = page.locator(`${t('plan-task-pr')}[data-branch-id="b_bill"]`);
  await expect(bill.locator('[data-part="comments"]')).toHaveText('3 comments');
  await expect(bill.locator('[data-part="reviews"]')).toHaveText('1 review');
  const closed = page.locator(`${t('plan-task-pr')}[data-branch-id="b_billdash"]`);
  await expect(closed.locator('[data-part="state"]')).toHaveText(/^Closed without merge/);
  await expect(closed.locator('[data-part="comments"]')).toHaveText('2 comments');
});
