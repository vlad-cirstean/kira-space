import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { adeBoardSnapshot, openPlan } from './support/adeV2';

// A pair whose conflict check failed all retries reads as unknown, never clean or conflicting.

type PairFx = { a: string; b: string; checking?: boolean; checkFailed?: boolean };

const kinds = (page: import('@workbench/testing/ui/driver/api').UiPage) =>
  page
    .locator('[data-testid="ade-tag"]')
    .evaluateAll((els) => els.map((el) => el.getAttribute('data-kind')));

const FAILED = ['b_bill', 'b_billdash'];

test('a pair whose check failed shows unknown on every own branch, not clean or ordered', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    adeBoardSnapshot((b) => {
      const pairs = b.pairs as (PairFx & { shared: string[] })[];
      pairs.push({ ...pairs[0], b: 'b_sara', a: 'b_billdash' });
      for (const pair of pairs) {
        pair.shared = ['src/payments/client.ts'];
        pair.checkFailed = true;
      }
    }),
  ]);
  for (const id of FAILED) {
    const tag = page.locator(
      `[data-branch-id="${id}"] [data-testid="ade-tag"][data-kind="checkFailed"]`,
    );
    await expect(tag).toBeVisible();
    await tag.hover();
    await expect(page.locator('[data-slot="tooltip-content"]').first()).toContainText(
      'refresh to retry',
    );
  }
});

test('a pair still checking shows checking, not unknown', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    adeBoardSnapshot((b) => {
      (b.pairs as PairFx[])[0].checking = true;
    }),
  ]);
  await expect(page.locator('[data-testid="ade-tag"][data-kind="checking"]').first()).toBeVisible();
  expect((await kinds(page)).filter((k) => k === 'checkFailed')).toHaveLength(0);
});

test('a pair without the flags shows no unknown state', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await expect(page.locator('[data-testid="ade-tag"]').first()).toBeVisible();
  expect((await kinds(page)).filter((k) => k === 'checkFailed')).toHaveLength(0);
});
