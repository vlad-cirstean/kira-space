import { expect } from '@workbench/testing/ui/driver/expect';
import { test } from './fixtures';
import { openPlan, openTask } from './support/adeV2';
import { t } from './support/capture';

// Main tab of a multi-branch task: branches first, in the Plan's row look. Frontend only; no
// backend half.

const mine = (id: string) => `${t('ade-task-branch')}[data-branch-id="${id}"]`;
const BRANCHES = ['b_meter', 'b_bill', 'b_billdash'];

test('branches stack together, and stacked rows indent', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await expect(page.locator(t('ade-task-branch'))).toHaveCount(3);
  const ids = await page
    .locator(t('ade-task-branch'))
    .evaluateAll((els) => els.map((e) => (e as HTMLElement).dataset.branchId));
  expect(ids).toEqual(BRANCHES);
  const depth = async (id: string) =>
    Number(await page.locator(mine(id)).getAttribute('data-depth'));
  expect(await depth('b_billdash')).toBeGreaterThan(await depth('b_bill'));
});

test('a panel row reads like its Plan row', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  const plan = (id: string) =>
    page.locator(`${t('ade-branch-row')}[data-branch-id="${id}"] ${t('ade-tag')}`);
  const planTags: Record<string, { kind: string | null; icon: string | null }> = {};
  for (const id of BRANCHES) {
    planTags[id] = {
      kind: await plan(id).getAttribute('data-kind'),
      icon: await plan(id).getAttribute('data-icon'),
    };
  }
  await openTask(page, 'T_bill');
  for (const id of BRANCHES) {
    const tag = page.locator(`${mine(id)} ${t('ade-tag')}`);
    await expect(tag).toHaveAttribute('data-kind', planTags[id]?.kind ?? '');
    await expect(tag).toHaveAttribute('data-icon', planTags[id]?.icon ?? '');
    await expect(page.locator(`${mine(id)} ${t('ade-branch-repo')}`)).toBeVisible();
  }
  await expect(page.locator(`${mine('b_billdash')} ${t('ade-base-marker')}`)).toBeVisible();
});

test('a panel row without an action is not a tab stop', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  for (const id of BRANCHES) {
    const row = page.locator(mine(id));
    await expect(row).not.toHaveAttribute('role', 'button');
    await expect(row).not.toHaveAttribute('tabindex', /.*/);
  }
});

test('the PR line shows state, base and checks under its branch only', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  const line = page.locator(`${t('ade-task-branch-pr')}[data-branch-id="b_bill"]`);
  const glyph = line.locator(t('ade-task-branch-pr-state'));
  await expect(glyph).toHaveAttribute('data-pr-state', 'open');
  await expect(line.locator(t('ade-task-branch-pr-base'))).toHaveText('→ main');
  await expect(glyph).toHaveAttribute('data-checks', 'failure');
  await expect(page.locator(`${t('ade-task-branch-pr')}[data-branch-id="b_billdash"]`)).toHaveCount(
    0,
  );
});

test('the edit menu opens and closes', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch);
  await openTask(page, 'T_bill');
  await page
    .locator(`${t('ade-task-branch-item')}[data-branch-id="b_bill"] ${t('ade-task-branch-menu')}`)
    .click();
  await expect(page.locator(t('ade-task-branch-menu-content'))).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator(t('ade-task-branch-menu-content'))).toHaveCount(0);
});
