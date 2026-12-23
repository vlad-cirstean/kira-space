import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { webLocator } from '@workbench/testing/ui/webOnly';

export type KeyBox = { x: number; y: number; w: number; h: number; right: number };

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
  return webLocator(root).evaluate(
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
