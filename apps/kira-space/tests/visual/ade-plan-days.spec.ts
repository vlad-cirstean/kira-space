import { expect, test } from '../ui/fixtures';
import { bandOf, openPlan } from '../ui/support/adeV2';

// Today fill, today bar, a normal day's bar and the gap between them; a hatched weekend band.

test('plan day bars', async ({ relaunch }) => {
  const { window } = await openPlan(relaunch);
  await window.setViewportSize({ width: 1400, height: 1800 });
  const a = await bandOf(window, 0).boundingBox();
  const b = await bandOf(window, 1).boundingBox();
  if (!a || !b) throw new Error('bands missing');
  const clip = {
    x: a.x - 16,
    y: a.y,
    width: a.width + 16,
    height: b.y + b.height - a.y,
  };
  await expect(window).toHaveScreenshot('plan-day-bars.png', { clip });
});

test('plan weekend band', async ({ relaunch }) => {
  const { window } = await openPlan(relaunch);
  await window.setViewportSize({ width: 1400, height: 1800 });
  const box = await window
    .locator('[data-testid="ade-day-band"][data-weekend]')
    .first()
    .boundingBox();
  if (!box) throw new Error('weekend band missing');
  const clip = { x: box.x - 16, y: box.y, width: box.width + 16, height: box.height };
  await expect(window).toHaveScreenshot('plan-weekend-band.png', { clip });
});
