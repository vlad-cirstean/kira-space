import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { onWeb, otherDriver, style } from '@workbench/testing/ui/driver/web';
import { webEval, webEvalAll } from '@workbench/testing/ui/webOnly';

// Element geometry for the approval alignment specs: every check is within 1px.
export const TOL = 1;

export async function box(l: UiLocator) {
  const b = await l.boundingBox();
  if (!b) throw new Error(`no box for ${l}`);
  return b;
}
export const left = async (l: UiLocator) => (await box(l)).x;
export const right = async (l: UiLocator) => {
  const b = await box(l);
  return b.x + b.width;
};
export function near(actual: number, expected: number, what: string) {
  expect(Math.abs(actual - expected), `${what}: ${actual} vs ${expected}`).toBeLessThanOrEqual(TOL);
}

/** The alphabetic baseline of an element's first text line, measured with a zero-size inline-block
 * probe. GPUI states no baseline, so there it is the line's middle: these rows centre their
 * items. */
export async function baseline(l: UiLocator): Promise<number> {
  if (otherDriver(l.page())) {
    const b = await box(l);
    return b.y + b.height / 2;
  }
  return webEval(l, (el) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let text: Text | null = null;
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if ((n.textContent ?? '').trim() !== '') {
        text = n as Text;
        break;
      }
    }
    if (!text) throw new Error('no text to measure');
    const parent = text.parentNode as Node;
    const start = (text.textContent ?? '').search(/\S/);
    const first = start > 0 ? text.splitText(start) : text;
    const rest = first.splitText(1);
    const wrap = document.createElement('span');
    parent.insertBefore(wrap, first);
    wrap.appendChild(first);
    const probe = document.createElement('span');
    probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
    wrap.appendChild(probe);
    const y = probe.getBoundingClientRect().top;
    parent.insertBefore(first, wrap);
    wrap.remove();
    first.textContent = (first.textContent ?? '') + (rest.textContent ?? '');
    rest.remove();
    return y;
  });
}

/** An editor in a dialog box paints no background of its own, so the box shows through. */
export async function expectFlushEditor(editors: UiLocator, margin: UiLocator): Promise<void> {
  await onWeb(editors.page(), async () => {
    const colours = await webEvalAll(editors, (els) =>
      els.map((e) => `${e.className}=${getComputedStyle(e).backgroundColor}`),
    );
    expect(
      colours.filter((c) => !c.endsWith('=rgba(0, 0, 0, 0)')),
      'opaque editor layers',
    ).toEqual([]);
  });
  if (otherDriver(editors.page())) {
    for (const editor of await editors.all()) {
      await expect(editor).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    }
  }
  if (await margin.count()) expect((await box(margin)).width).toBeLessThanOrEqual(TOL);
}

/** Digits of equal width, which only a browser names; the steady width is read by the caller. */
export async function expectTabularDigits(l: UiLocator): Promise<void> {
  await onWeb(l.page(), async () => {
    expect(await style(l, 'font-variant-numeric')).toContain('tabular-nums');
  });
}

/** The terms and definitions of an item's details: a list's alternating children on the web, the
 * marked halves of each key and value row on GPUI. */
export function detailColumns(section: UiLocator): { terms: UiLocator; definitions: UiLocator } {
  if (otherDriver(section.page())) {
    return {
      terms: section.getByTestId('key-value-term'),
      definitions: section.getByTestId('key-value-definition'),
    };
  }
  const list = section.locator('[data-testid="approval-details"]');
  return {
    terms: list.locator(':scope > :nth-child(2n+1)'),
    definitions: list.locator(':scope > :nth-child(2n)'),
  };
}

/** A brief's first paragraph. GPUI's markdown states no paragraph role, so there it is the brief's
 * own box, which starts where its first paragraph does. */
export function firstParagraph(brief: UiLocator): UiLocator {
  return otherDriver(brief.page()) ? brief : brief.getByRole('paragraph').first();
}

/** A result table's header cells, padding included: the web marks the cell itself, GPUI's
 * `db-mcp-preview-column` is the label inside its cell. */
export function headerCells(scope: UiLocator): UiLocator {
  return scope.getByTestId(
    otherDriver(scope.page()) ? 'db-mcp-preview-column-cell' : 'db-mcp-preview-column',
  );
}
