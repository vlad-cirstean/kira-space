import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { part } from '@workbench/testing/ui/driver/parts';
import { wordPoint } from '@workbench/testing/ui/driver/web';

// One shared copy of typeInto/hoverWord.

/** Types `text` into a Monaco `view` per keystroke, or with `{ paste: true }` as `.insertText`. */
export async function typeInto(
  view: UiLocator,
  page: UiPage,
  text: string,
  options: { paste?: boolean } = {},
): Promise<void> {
  await view.locator(part('editor-lines')).click();
  if (options.paste) {
    await page.keyboard.insertText(text);
  } else {
    await page.keyboard.type(text);
  }
}

/**
 * Hovers `word` as a genuine leave-then-enter: Monaco arms its hover delay only on a fresh "entered
 * this token" transition.
 */
export async function hoverWord(page: UiPage, view: UiLocator, word: string): Promise<void> {
  const point = await wordPoint(view.locator(part('editor-lines')), word);
  if (!point) throw new Error(`hoverWord: "${word}" not found in the editor lines`);
  await page.mouse.move(0, 0);
  await page.mouse.move(point.x, point.y);
}
