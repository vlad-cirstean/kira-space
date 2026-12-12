import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, test } from './fixtures';

// Catalog wording on the phone: empty Later lists, pairing screen.

const t = (id: string) => `[data-testid="${id}"]`;

test('the pairing screen titles itself with the product name', async ({ page, app }) => {
  await app();
  await expect(page.locator(t('pair-screen')).getByRole('heading', { level: 1 })).toHaveText(
    'Kira Space',
  );
  await expect(page.locator(t('pair-request'))).toHaveText('Request access');
});

test('empty Later and Backlog lists say so', async ({ page, app, server }) => {
  server.state.auth = 'ok';
  const board = JSON.parse(
    readFileSync(resolve(__dirname, '../fixtures/ade-v2/board.json'), 'utf8'),
  ) as { tasks: unknown[] };
  server.state.replies.board = { ...board, tasks: [] };
  await app();
  await page.locator(t('tab-later')).click();
  await expect(page.locator(`${t('later-shelf-later')} ${t('later-empty')}`)).toHaveText(
    'Nothing in later yet',
  );
  await expect(page.locator(`${t('later-shelf-backlog')} ${t('later-empty')}`)).toHaveText(
    'Nothing on the backlog yet',
  );
});
