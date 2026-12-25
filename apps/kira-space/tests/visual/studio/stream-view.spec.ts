import {
  controlSnapshots as kafkaControl,
  portSnapshots as kafkaPorts,
} from '../../ipc/kafka/kafka.fixture';
import { expect, look, studioTest as test } from '../../ui/fixtures';
import { connectFirst } from '../../ui/studio/support/connect';
import { expandRow, findRow } from '../../ui/studio/support/tree';
import { settleFonts } from './support/settle';

test('kafka stream at rest', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: kafkaControl, stream: kafkaPorts });
  await connectFirst(page);
  await expandRow(page, '');
  await (await findRow(page, 'topic:orders')).dblclick();
  await expect(page.locator('[data-testid="stream-row"]').first()).toBeVisible({ timeout: 15_000 });

  await settleFonts(page);
  await look(page, 'stream-view.png', { picture: false });
});
