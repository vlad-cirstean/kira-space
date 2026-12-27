import { part } from '@workbench/testing/ui/driver/parts';
import { expect, reviewTest as test } from '../../ui/fixtures';
import { STORY_LAUNCH, storyReview } from '../support/buildStory';
import { shoot } from '../support/shoot';

const t = (id: string) => `[data-testid="${id}"]`;

test('build review window', async ({ relaunch, consoleErrors }) => {
  const { control, gitStream } = storyReview();
  const { window: win } = await relaunch({ ...STORY_LAUNCH, control, gitStream });
  await win.locator(t('ade-review-window')).waitFor();
  await win
    .locator(`${t('review-files-tree')} ${t('file-tree-row')}`, { hasText: 'exportCsv.ts' })
    .click();
  // Site images show the inline diff; the app default stays side by side.
  await expect(win.locator(t('repo-diff-layout-inline'))).toBeVisible({ timeout: 15_000 });
  await win.locator(t('repo-diff-layout-inline')).click();
  const modified = win.locator(t('repo-diff-editor')).locator(part('diff-modified'));
  await expect(modified.locator(part('review-line-number-comment')).first()).toBeVisible({
    timeout: 15_000,
  });
  await expect(modified.locator(part('review-line-number-comment'))).toHaveCount(2);
  await expect(win.locator(t('repo-diff-editor')).locator(part('diff-editor'))).toHaveAttribute(
    'data-layout',
    'inline',
  );
  await shoot(win, 'build-review-window', consoleErrors);
  await win.locator(t('ade-review-forward-bar')).waitFor();
  await shoot(win, 'build-review-forward', consoleErrors);

  await modified.locator(part('review-line-number-comment')).first().click();
  await expect(win.locator(t('review-thread'))).toBeVisible();
  await shoot(win, 'build-review-thread', consoleErrors);

  await win.locator(t('ade-review-actions-trigger')).click();
  await shoot(win, 'build-review-actions', consoleErrors);
});
