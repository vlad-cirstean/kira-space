import type { Locator, Page } from '@playwright/test';

/** Opens the Plan tab, then the cart-total task's detail screen. */
export async function openPlanCard(page: Page): Promise<Locator> {
  await page.locator('[data-testid="tab-plan"]').click();
  await page
    .locator('[data-testid="plan-task"]')
    .filter({ hasText: 'Cart total test fails intermittently' })
    .locator('[data-testid="plan-task-link"]')
    .click();
  return page.locator('[data-testid="task-screen"]');
}
