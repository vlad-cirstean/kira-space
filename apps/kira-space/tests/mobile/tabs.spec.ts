import { BAND_RGB } from '../ui/support/adeV2';
import { contract } from '../ui/support/contract';
import { expect, test } from './fixtures';

// The three read-only tabs against the committed ADE fixtures.

const t = (id: string) => `[data-testid="${id}"]`;

test.beforeEach(async ({ app, server }, info) => {
  server.state.auth = 'ok';
  if (info.title.startsWith('contract:'))
    server.state.replies.board = contract('ade-shelf', 'AdeTaskService.Board#shelves');
  await app();
});

test('Need you is the landing tab: urgent items first, badge and footer', async ({ page }) => {
  await expect(page.locator(t('needs-screen'))).toBeVisible();
  const kinds = await page
    .locator(t('needs-item'))
    .evaluateAll((els) => els.map((e) => e.getAttribute('data-kind')));
  expect(kinds).toEqual(['failed', 'setup failed', 'stale merge', 'stale merge']);
  await expect(page.locator(t('tab-needs-badge'))).toHaveText('4');
  await expect(page.locator(t('needs-footer'))).toHaveText(
    '10 background runs · 3 interactive sessions',
  );
});

test('Later lists undated tasks and expands notes', async ({ page }) => {
  await page.locator(t('tab-later')).click();
  await expect(page).toHaveURL(/\/later$/);
  const items = page.locator(`${t('later-shelf-later')} ${t('later-item')}`);
  await expect(items.first()).toBeVisible();
  await items.first().locator('button').click();
  await expect(page.locator(t('later-notes'))).toHaveText('No notes');
});

test('contract: Later and Backlog list what the backend returns', async ({ page }) => {
  await page.locator(t('tab-later')).click();
  const titles = (shelf: string) =>
    page.locator(`${t(`later-shelf-${shelf}`)} ${t('later-item')}`).allInnerTexts();
  const later = await titles('later');
  expect(later.map((x) => x.split('\n')[0])).toEqual(['planned', 'one']);
  const backlog = await titles('backlog');
  expect(backlog.map((x) => x.split('\n')[0])).toEqual(['two']);
});

test('Plan groups tasks by day and expands a task into its steps', async ({ page }) => {
  await page.locator(t('tab-plan')).click();
  await expect(page).toHaveURL(/\/plan$/);
  const labels = await page
    .locator(`${t('plan-group')} [data-slot="section-heading"]`)
    .allTextContents();
  expect(labels.map((l) => l.trim())).toEqual([
    'Earlier',
    'Today',
    'Tomorrow',
    'Thu, Sep 24',
    'Fri, Sep 25',
    'Mon, Sep 28',
    'Tue, Sep 29',
    'Wed, Sep 30',
    'Later',
  ]);
  const cart = page
    .locator(t('plan-task'))
    .filter({ hasText: 'Cart total test fails intermittently' });
  await expect(cart.locator(t('ade-chip')).first()).toBeVisible();
  // Frontend half of mobileflow TestPhoneReadsRealAde (the board read carries each task's colour
  // slot): the head button sits on a task band and has no colour dot.
  const head = cart.locator('button').first();
  expect(BAND_RGB).toContain(await head.evaluate((el) => getComputedStyle(el).backgroundColor));
  await expect(head.locator('[data-slot="status-dot"]')).toHaveCount(0);
  await cart.locator('button').first().click();
  await expect(cart.locator(t('plan-steps'))).toBeVisible();
  await expect(cart.locator(t('plan-steps'))).toContainText('Release');
});

test('every tab fits the screen width', async ({ page }) => {
  for (const tab of ['needs', 'plan', 'later']) {
    await page.locator(t(`tab-${tab}`)).click();
    await expect(page.locator(t(`${tab}-screen`))).toBeVisible();
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  }
});

test('a board push refetches the board and the app never writes', async ({ page, server }) => {
  const boardReads = () => server.state.requests.filter((r) => r.path === '/api/ade/board').length;
  await expect(page.locator(t('connection-dot'))).toHaveAttribute('aria-label', 'Connection live');
  const before = boardReads();
  server.emit('kira:adetask:board', null);
  await expect.poll(boardReads).toBeGreaterThan(before);
  expect(server.nonGet()).toEqual([]);
});
