/** Web-only halves of tests both drivers run: node identity and roving focus, which a mark tree
 * has no notion of. */
import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { clipboard, onWeb, style } from '@workbench/testing/ui/driver/web';
import { webEval, webEvalAll } from '@workbench/testing/ui/webOnly';

/** In a browser one row carries the keyboard position, even scrolled out of view. */
export async function expectOneRovingRow(rows: UiLocator): Promise<void> {
  await onWeb(rows.page(), () =>
    expect(rows.and(rows.page().locator('[tabindex="0"]'))).toHaveCount(1),
  );
}

/** Stamps the nodes now; the returned check fails in a browser if any was rebuilt since. */
export async function keptNodes(nodes: UiLocator): Promise<() => Promise<void>> {
  const count = await nodes.count();
  await onWeb(nodes.page(), () =>
    webEvalAll(nodes, (found) => {
      for (const node of found) node.setAttribute('data-kept', 'kept');
    }),
  );
  return () =>
    onWeb(nodes.page(), async () => {
      const kept = await webEvalAll(
        nodes,
        (found) => found.filter((node) => node.getAttribute('data-kept') === 'kept').length,
      );
      expect(kept).toBe(count);
    });
}

/** Class names are how a browser draws a state; a mark states it in other ways. */
export async function expectWebClass(el: UiLocator, name: RegExp, has = true): Promise<void> {
  await onWeb(el.page(), async () => {
    if (has) await expect(el).toHaveClass(name);
    else await expect(el).not.toHaveClass(name);
  });
}

/** What only a browser can hold beside the codicons: no lucide glyph, no row shadow. */
export async function expectNoWebIconStrays(panel: UiLocator, row: UiLocator): Promise<void> {
  await onWeb(panel.page(), async () => {
    // shadcn's checkbox draws its check mark with lucide; every other glyph is a codicon.
    const stray = await webEvalAll(
      panel.locator(part('lucide-icon')),
      (els) => els.filter((el) => !el.closest('[data-slot^="checkbox"]')).length,
    );
    expect(stray).toBe(0);
    expect(await style(row, 'box-shadow')).toBe('none');
  });
}

/** A browser field is a textarea under a highlight overlay; the two must not drift. One element
 * draws both on GPUI. */
export async function expectOverlayAligned(field: UiLocator): Promise<void> {
  await onWeb(field.page(), () =>
    // The field takes its new height a frame after its text.
    expect(async () => {
      const sizes = await webEval(field, (el: HTMLTextAreaElement) => {
        const overlay = el.parentElement?.querySelector('.highlight-overlay') as HTMLElement;
        return {
          textarea: el.getBoundingClientRect().height,
          overlay: overlay.getBoundingClientRect().height,
          cut: el.scrollHeight - el.clientHeight,
        };
      });
      expect(Math.abs(sizes.textarea - sizes.overlay)).toBeLessThanOrEqual(1);
      expect(sizes.cut).toBeLessThanOrEqual(0);
    }).toPass(),
  );
}

/** Where the caret stands in a focused field. A browser says; elsewhere the text before it is
 * selected and copied. */
export async function caretAt(field: UiLocator): Promise<number> {
  const page = field.page();
  let at = -1;
  await onWeb(page, async () => {
    at = await webEval(field, (el: HTMLTextAreaElement) => el.selectionStart ?? 0);
  });
  if (at >= 0) return at;
  await page.keyboard.press('ControlOrMeta+Shift+Home');
  await page.keyboard.press('ControlOrMeta+c');
  return (await clipboard.read(page)).length;
}
