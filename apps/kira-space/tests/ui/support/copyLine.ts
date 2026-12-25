import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { clipboard, otherDriver, selectedText } from '@workbench/testing/ui/driver/web';
import { webEval } from '@workbench/testing/ui/webOnly';

/** Selects the first line of `body`, copies it, and reads what the copy took. A browser selects its
 * first block with a range and hears its `copy` events; another driver drags over the first line
 * and reads the clipboard. */
export async function copyFirstLine(
  page: UiPage,
  body: UiLocator,
): Promise<{ selected: string; copies: () => Promise<string[]> }> {
  if (otherDriver(page)) {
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
  await webEval(body, (el) => {
    const w = window as unknown as { __selectionCopied: string[] };
    w.__selectionCopied = [];
    document.addEventListener('copy', () => w.__selectionCopied.push(String(getSelection())));
    const first = el.querySelector('p, li, h1, h2, div') ?? el;
    const range = document.createRange();
    range.selectNodeContents(first);
    getSelection()?.removeAllRanges();
    getSelection()?.addRange(range);
  });
  const selected = await selectedText(page);
  await page.keyboard.press('ControlOrMeta+C');
  const copies = () =>
    webEval(page, () => (window as unknown as { __selectionCopied: string[] }).__selectionCopied);
  return { selected, copies };
}
