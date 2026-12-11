import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';

// Frontend half of mobileflow TestPhonePlanOrder: the phone shows the board the flow test built in
// the order the desktop Plan shows it.

const t = (id: string) => `[data-testid="${id}"]`;

test.beforeEach(async ({ server, app }) => {
  server.state.auth = 'ok';
  server.state.permissions = { write: true, agentInput: false };
  server.state.replies.board = contract('mobile-plan', 'http:GET /api/ade/board#plan-order');
  server.state.replies.planSettings = contract('mobile-plan', 'http:GET /api/ade/plan-settings');
  await app();
});

test('contract: the Plan lists the desktop bands and each band lists its tasks in desktop order', async ({
  page,
}) => {
  await page.locator(t('tab-plan')).click();
  await expect(page.locator(t('plan-task'))).toHaveCount(6);
  const bands = await page.locator(t('plan-group')).evaluateAll((els) =>
    els.map((el) => ({
      band: el.querySelector('[data-testid="plan-band-label"]')?.textContent?.trim(),
      tasks: [...el.querySelectorAll('[data-testid="plan-task-title"]')].map((x) =>
        x.textContent?.trim(),
      ),
    })),
  );
  expect(bands).toEqual([
    { band: 'Fri 18', tasks: ['Old bug'] },
    { band: 'Today', tasks: ['Fix cart', 'Ship login'] },
    { band: 'Wed 23', tasks: ['Write docs', 'Plan the sprint'] },
    { band: 'Further out', tasks: ['Spike'] },
  ]);
});

test('one heading per band; the off day and its span continuation add no band', async ({
  page,
}) => {
  await page.locator(t('tab-plan')).click();
  await expect(page.locator(t('plan-band-label'))).toHaveCount(4);
  await expect(page.locator(`${t('plan-band-label')}:text-is("Thu 24")`)).toHaveCount(0);
  await expect(page.locator(t('plan-band-overdue'))).toHaveCount(1);
});

test('Later and Backlog tasks stay off the Plan and show on Later', async ({ page }) => {
  await page.locator(t('tab-plan')).click();
  await expect(page.locator(t('plan-task'))).toHaveCount(6);
  await expect(page.locator(t('plan-task-title')).filter({ hasText: 'Triage' })).toHaveCount(0);
  await expect(page.locator(t('plan-task-title')).filter({ hasText: 'Someday' })).toHaveCount(0);
  await page.locator(t('tab-later')).click();
  await expect(page.locator(`${t('later-shelf-later')} ${t('later-item')}`)).toContainText([
    'Triage',
  ]);
  await expect(page.locator(`${t('later-shelf-backlog')} ${t('later-item')}`)).toContainText([
    'Someday',
  ]);
});
