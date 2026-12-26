// Docker screens no other look state draws, fed by the UI specs' fixtures. No committed picture.
import { expect, look, part, studioTest as test } from '../ui/fixtures';
import {
  ENDPOINT,
  openContainer,
  openDocker,
  setupDocker,
} from '../ui/studio/support/dockerFixture';

const t = (id: string) => `[data-testid="${id}"]`;

test('docker unavailable', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch, {
    status: {
      state: 'unavailable',
      reason: 'daemon-down',
      message: 'connection refused',
      endpoint: ENDPOINT,
    },
  });
  await openDocker(page);
  await expect(page.locator(t('docker-unavailable'))).toBeVisible();
  await look(page, 'docker-unavailable.png', { picture: false });
});

for (const [tab, list] of [
  ['networks', 'docker-network-list'],
  ['volumes', 'docker-volume-list'],
] as const) {
  test(`docker ${tab}`, async ({ relaunch }) => {
    const { page } = await setupDocker(relaunch);
    await openDocker(page);
    await page.locator(t(`docker-section-${tab}`)).click();
    await page
      .locator(`${t(list)} ${t('docker-row')}`)
      .first()
      .click();
    await look(page, `docker-${tab}.png`, { picture: false });
  });
}

test('docker exec', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch);
  await openDocker(page);
  await openContainer(page, 'solo', 'terminal');
  await expect(page.locator(t('docker-exec-empty'))).toBeVisible();
  await look(page, 'docker-exec-empty.png', { picture: false });
  await page.locator(t('docker-exec-new')).click();
  await expect(page.locator(t('docker-exec-chip'))).toHaveCount(1);
  await expect(page.locator(part('terminal-rows'))).toBeVisible();
  await look(page, 'docker-exec.png', { picture: false });
});
