import { expect } from '@playwright/test';
import { webPage } from '@workbench/testing/ui/driver/web';
import { webLocator } from '@workbench/testing/ui/webOnly';
import { reviewTest } from '../ui/fixtures';
import { HUNK_COMMENT, openHunkDiff, renderedLine, t } from '../ui/support/reviewHunkDiff';

// The review diff's compact gutter: hunk row, commented line, open thread with a long body, hover
// add mark.

reviewTest('review diff gutter and open thread', async ({ relaunch }) => {
  const comment = {
    ...HUNK_COMMENT,
    range: { start: 99, end: 99 },
    body: Array.from(
      { length: 6 },
      (_, i) => `Review note ${i + 1}: keep this branch free of the fallback.`,
    ).join('\n'),
  };
  const opened = await openHunkDiff(relaunch, { comments: [comment] });
  const page = webPage(opened.page);
  const modified = webLocator(opened.modified);
  await page.setViewportSize({ width: 1400, height: 900 });
  await expect(webLocator(renderedLine(modified, 'CHANGED 100'))).toHaveCount(1, {
    timeout: 15_000,
  });
  await modified.locator('.kira-review-ln-comment').click();
  await expect(page.locator(t('review-thread'))).toBeVisible();
  await renderedLine(modified, 'line 102').hover();
  await expect(page.locator(t('repo-diff-editor'))).toHaveScreenshot('review-diff-gutter.png');
});
