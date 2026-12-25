import { expect, look, studioTest as test } from '../../ui/fixtures';
import { openContainer, openDocker, setupDocker } from '../../ui/studio/support/dockerFixture';
import { settleFonts } from './support/settle';

// The Docker screen, compared with GPUI only: panel rows, container overview and images.

test('docker lists and detail', async ({ relaunch }) => {
  const { page } = await setupDocker(relaunch);
  await page.setViewportSize({ width: 1400, height: 900 });
  await openDocker(page);
  await expect(page.locator('[data-testid="docker-row"]')).toHaveCount(4);
  await openContainer(page, 'solo', 'overview');
  await settleFonts(page);
  await look(page, 'docker-container.png', {
    picture: false,
  });
  await openContainer(page, 'solo', 'logs');
  await look(page.locator('[data-testid="docker-container-detail"]'), 'docker-logs.png', {
    picture: false,
  });
  await page.locator('[data-testid="docker-section-images"]').click();
  await expect(page.locator('[data-testid="docker-row"]').first()).toBeVisible();
  await look(page.locator('[data-testid="docker-panel"]'), 'docker-images.png', {
    picture: false,
  });
});
