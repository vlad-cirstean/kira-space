// The capture popup, fed by the UI specs' contracts. No committed picture.
// `mac: false`: a GPUI picture run cannot take another platform.
import { expect, look } from '../ui/fixtures';
import {
  captureControl,
  changeRequestItem,
  emptyItem,
  captureTest as test,
  textItem,
} from '../ui/support/capture';

for (const [name, item] of [
  ['text', textItem],
  ['change-request', changeRequestItem],
  ['empty', emptyItem],
] as const) {
  test(`capture: ${name}`, async ({ relaunch }) => {
    const { window: page } = await relaunch({ control: captureControl(item), mac: false });
    await expect(page.locator('[data-testid="capture-window"]')).toBeVisible();
    await look(page, `capture-${name}.png`, { picture: false });
  });
}
