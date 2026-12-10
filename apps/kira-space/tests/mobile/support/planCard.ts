import type { Locator, Page } from '@playwright/test';

/** Opens the Plan tab and expands the cart-total task card. */
export async function openPlanCard(page: Page): Promise<Locator> {
  await page.locator('[data-testid="tab-plan"]').click();
  const card = page
    .locator('[data-testid="plan-task"]')
    .filter({ hasText: 'Cart total test fails intermittently' });
  await card.locator('button').first().click();
  return card;
}
