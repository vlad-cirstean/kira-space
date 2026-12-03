import type { Locator, Page } from '@playwright/test';

// One shared copy of typeInto/hoverWord.

/** Types `text` into a Monaco `view` per keystroke, or with `{ paste: true }` as `.insertText` (no keystroke events). */
export async function typeInto(
  view: Locator,
  page: Page,
  text: string,
  options: { paste?: boolean } = {},
): Promise<void> {
  await view.locator('.view-lines').click();
  if (options.paste) {
    await page.keyboard.insertText(text);
  } else {
    await page.keyboard.type(text);
  }
}

/** Hovers `word` in a Monaco `view` as a genuine leave-then-enter: Monaco's hover controller arms its delay timer only on a fresh "entered this token" transition. */
export async function hoverWord(page: Page, view: Locator, word: string): Promise<void> {
  const point = await view.locator('.view-lines').evaluate((el, w) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const idx = (node.textContent ?? '').indexOf(w);
      if (idx >= 0) {
        const range = document.createRange();
        range.setStart(node, idx);
        range.setEnd(node, idx + w.length);
        const rect = range.getBoundingClientRect();
        return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
      }
    }
    return null;
  }, word);
  if (!point) throw new Error(`hoverWord: "${word}" not found in .view-lines`);
  await page.mouse.move(0, 0);
  await page.mouse.move(point.x, point.y);
}
