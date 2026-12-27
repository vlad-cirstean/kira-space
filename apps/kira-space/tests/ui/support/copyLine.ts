import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { clipboard, selectedText } from '@workbench/testing/ui/driver/ops';

/** Drags over the first line of `body`, copies it, and reads what the copy took. */
export async function copyFirstLine(
  page: UiPage,
  body: UiLocator,
): Promise<{ selected: string; copies: () => Promise<string[]> }> {
  const box = await body.boundingBox();
  if (!box) throw new Error('nothing to select');
  const y = box.y + 8;
  await page.mouse.move(box.x + 1, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 1, y);
  await page.mouse.up();
  // The selection ends on the line's own breaks, which a copy drops.
  const selected = (await selectedText(page)).trimEnd();
  await page.keyboard.press('ControlOrMeta+C');
  return { selected, copies: async () => [await clipboard.read(page)] };
}
