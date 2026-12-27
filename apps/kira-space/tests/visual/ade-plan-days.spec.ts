import { look, test } from '../ui/fixtures';
import { openPlan } from '../ui/support/adeV2';

// Today fill, today bar, a normal day's bar and the gap between them; a hatched weekend band.

test('plan day bars', async ({ relaunch }) => {
  const { window } = await openPlan(relaunch);
  await window.setViewportSize({ width: 1400, height: 1800 });
  await look(window, 'plan-day-bars.png');
});

test('plan weekend band', async ({ relaunch }) => {
  const { window } = await openPlan(relaunch);
  await window.setViewportSize({ width: 1400, height: 1800 });
  await look(window, 'plan-weekend-band.png');
});
