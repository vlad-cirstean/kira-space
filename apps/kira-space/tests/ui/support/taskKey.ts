import type { Locator } from '@playwright/test';
import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { hasDriver, style } from '@workbench/testing/ui/driver/ops';

type KeyBox = { x: number; y: number; w: number; h: number; right: number };

export type KeyGeometry = {
  root: KeyBox;
  title: KeyBox;
  key: KeyBox | null;
  keyClipped: boolean;
  titleEllipsed: boolean;
  keyAfterTitle: boolean;
};

/** Boxes of a task head's title and Jira key, and how they sit against each other. */
export async function keyGeometry(
  root: UiLocator,
  titleSel: string,
  keySel: string,
): Promise<KeyGeometry> {
  if (hasDriver(root.page())) return markGeometry(root, titleSel, keySel);
  // The phone app's specs run in a browser, with no driver.
  return (root as unknown as Locator).evaluate(
    (el, [ts, ks]) => {
      const box = (e: Element | null): KeyBox | null => {
        const b = e?.getBoundingClientRect();
        return b ? { x: b.x, y: b.y, w: b.width, h: b.height, right: b.right } : null;
      };
      const title = el.querySelector(ts as string);
      const key = el.querySelector(ks as string) as HTMLElement | null;
      const rootBox = box(el);
      const titleBox = box(title);
      if (!rootBox || !titleBox) throw new Error('head or title missing');
      const spans = title ? [title, ...title.querySelectorAll('*')] : [];
      return {
        root: rootBox,
        title: titleBox,
        key: box(key),
        keyClipped: key ? key.scrollWidth > key.clientWidth : false,
        titleEllipsed: spans.some((s) => s.scrollWidth > s.clientWidth),
        keyAfterTitle: !!title && !!key && !!(title.compareDocumentPosition(key) & 4),
      };
    },
    [titleSel, keySel],
  );
}

/** The same from the drawn marks: a text that does not fit is drawn cut with an ellipsis, and the
 * key follows the title where it starts past the title's left edge. */
async function markGeometry(
  root: UiLocator,
  titleSel: string,
  keySel: string,
): Promise<KeyGeometry> {
  const box = async (of: UiLocator): Promise<KeyBox | null> => {
    const b = (await of.count()) > 0 ? await of.boundingBox() : null;
    return b ? { x: b.x, y: b.y, w: b.width, h: b.height, right: b.x + b.width } : null;
  };
  const cut = async (of: UiLocator) => (await style(of, 'text-overflow')) === 'ellipsis';
  const title = root.locator(titleSel);
  const key = root.locator(keySel);
  const [rootBox, titleBox, keyBox] = await Promise.all([box(root), box(title), box(key)]);
  if (!rootBox || !titleBox) throw new Error('head or title missing');
  return {
    root: rootBox,
    title: titleBox,
    key: keyBox,
    keyClipped: keyBox ? await cut(key) : false,
    titleEllipsed: await cut(title),
    keyAfterTitle: !!keyBox && keyBox.x > titleBox.x,
  };
}
