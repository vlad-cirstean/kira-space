import { expect, look, studioTest as test } from '../../ui/fixtures';
import { openPrivacyTab } from '../../ui/studio/support/privacyTab';

// The connection Privacy tab at rest: two rules (one naming a table), column review with one
// waiting column, and the empty tab.

test('privacy tab with rules and a waiting column', async ({ relaunch }) => {
  const page = await openPrivacyTab(relaunch, {
    masks: [
      { table: 'public.elsewhere', column: 'secret', kind: 'email' },
      { column: 'created_at', kind: 'date' },
    ],
    reviewed: ['notes.id', 'other.id'],
  });
  await expect(page.locator('[data-testid="connection-privacy-review-row"]')).toHaveCount(1);
  await look(page.locator('[data-testid="connection-file-dialog"]'), 'connection-privacy-tab.png');
  await look(
    page.locator('[data-testid="connection-privacy-review"]'),
    'connection-privacy-review.png',
  );
});

test('privacy tab with no rules', async ({ relaunch }) => {
  const page = await openPrivacyTab(relaunch);
  await expect(page.locator('[data-testid="mask-rule-empty"]')).toBeVisible();
  await look(
    page.locator('[data-testid="connection-file-dialog"]'),
    'connection-privacy-empty.png',
  );
});
