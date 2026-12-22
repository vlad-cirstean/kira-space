// The pinned-gutter checks of `apps/kira-space/tests/ui/studio/slick-grid.spec.ts` against the
// GPUI grid, from the same scenario module.

import {
  expectActiveCellClearsGutter,
  expectWheelOverGutterScrolls,
} from '../../../../apps/kira-space/tests/ui/studio/support/gutterScenarios';
import { studioTest as test } from './fixtures';
import { CONTROL, connectAndOpenSpikeGrid, PORT } from './support/spikeGrid';

test('P182 — keyboard navigation past the right edge keeps the active cell clear of the pinned gutter and the edge', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectActiveCellClearsGutter(page);
});

test('P182 — the wheel over the gutter scrolls the grid', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL, stream: PORT });
  await connectAndOpenSpikeGrid(page);
  await expectWheelOverGutterScrolls(page);
});
