import { expect, reviewTest, test } from '../ui/fixtures';
import { openWindow, t } from '../ui/support/adeReviewStep';
import { adeFixture, type LibraryFx, openLibraryStep } from '../ui/support/adeV2';

// Review window Workflow tab after an agent round; step editor with a review step.

reviewTest('review window workflow tab after a round', async ({ relaunch }) => {
  const { page } = await openWindow(relaunch, 'answered');
  await page.setViewportSize({ width: 1400, height: 900 });
  await expect(page.locator(t('ade-review-comment'))).toHaveCount(3);
  await expect(page.locator(t('ade-review-right'))).toHaveScreenshot('review-step-panel.png');
});

test('step editor with a review step', async ({ relaunch }) => {
  const fx = adeFixture<LibraryFx>('workflows');
  const tests = fx.workflows[0]?.workflow?.steps.find((s) => s.id === 'tests') as
    | Record<string, unknown>
    | undefined;
  if (tests) {
    tests.prompt = '';
    tests.kind = 'review';
    tests.review = { sendTo: 'implementer', implementer: '' };
    tests.maxReturns = 0;
    tests.results = [
      { id: 'approved', ok: true, description: '', next: 'next', loop: false },
      { id: 'rejected', ok: false, description: '', next: 'stop', loop: false },
    ];
  }
  const { window } = await openLibraryStep(relaunch, ['tests'], [], fx);
  await window.setViewportSize({ width: 1400, height: 1750 });
  await expect(window.locator(t('ade-wf-step-review'))).toBeVisible();
  await expect(window.locator(t('ade-step-form'))).toHaveScreenshot('step-editor-review.png');
});
