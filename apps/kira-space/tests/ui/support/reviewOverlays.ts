// What only Monaco can show: the classes and computed styles of the painted review and diff
// overlays. Each check runs on web and does nothing where there is no browser.

import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { part } from '@workbench/testing/ui/driver/parts';
import { onWeb } from '@workbench/testing/ui/driver/web';
import { webEval } from '@workbench/testing/ui/webOnly';

interface Row {
  classes: string[];
  background: string;
  shadow: string;
}
type Overlays = Record<string, { content: Row; margin: Row }>;

// Per rendered line: classes, computed background and box-shadow of every overlay node; rows pair
// with lines by `top`.
async function overlays(pane: UiLocator): Promise<Overlays> {
  return webEval(pane, (el): Overlays => {
    const row = (line: Element | undefined): Row => {
      const nodes = line ? Array.from(line.querySelectorAll('div')) : [];
      const styled = nodes
        .filter((n) => n.classList.contains('cdr') || n.classList.contains('cmdr'))
        .map((n) => getComputedStyle(n));
      return {
        classes: nodes.flatMap((n) => Array.from(n.classList)),
        background: styled.map((s) => s.backgroundColor).join('|'),
        shadow: styled.map((s) => s.boxShadow).join('|'),
      };
    };
    const at = (sel: string, top: string) =>
      Array.from(el.querySelectorAll(`${sel} > div`)).find(
        (d) => (d as HTMLElement).style.top === top,
      );
    const out: Overlays = {};
    for (const l of Array.from(el.querySelectorAll('.view-lines .view-line'))) {
      const top = (l as HTMLElement).style.top;
      const text = (l.textContent ?? '').replace(/\u00a0/g, ' ').trim();
      out[text] = {
        content: row(at('.view-overlays', top)),
        margin: row(at('.margin-view-overlays', top)),
      };
    }
    return out;
  });
}

const okColor = (pane: UiLocator) =>
  webEval(pane, () => {
    const probe = document.createElement('div');
    probe.style.color = 'var(--kira-ok)';
    document.body.append(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  });

const TINT = 'kira-review-line-reviewed';
const hasRail = (r: Row, ok: string) => r.classes.includes(TINT) && r.shadow.includes(ok);

const webOnly = (locator: UiLocator, check: () => Promise<void>) => onWeb(locator.page(), check);

/** The since-review pane: only LINE2 and line5 are added, the rail sits in the margin. */
export const expectSinceReviewStyles = (pane: UiLocator) =>
  webOnly(pane, async () => {
    const ok = await okColor(pane);
    const o = await overlays(pane);
    // The content area never carries the review class.
    for (const [name, r] of Object.entries(o)) {
      expect(r.content.classes.includes(TINT)).toBe(false);
      expect([name, r.content.classes.includes('line-insert')]).toEqual([
        name,
        name === 'LINE2' || name === 'line5',
      ]);
    }
    // Reviewed unchanged lines paint no review tint.
    for (const name of ['line1', 'line3', 'line4']) {
      const r = o[name];
      expect(r?.content.background.includes('87, 188, 138')).toBe(false);
      expect(r && hasRail(r.margin, ok)).toBe(true);
    }
    for (const name of ['LINE2', 'line5']) {
      const r = o[name];
      expect(r && hasRail(r.margin, ok)).toBe(false);
    }
  });

export const expectNoReviewClass = (pane: UiLocator) =>
  webOnly(pane, async () => {
    const o = await overlays(pane);
    expect(
      Object.values(o).some(
        (r) => r.content.classes.includes(TINT) || r.margin.classes.includes(TINT),
      ),
    ).toBe(false);
  });

// Monaco's own added-line colour: the same for an unreviewed and a reviewed file.
const ADDED = 'rgba(155, 185, 85, 0.2)|rgba(156, 204, 44, 0.2)';

export const expectAddedBackground = (pane: UiLocator, reviewed: boolean) =>
  webOnly(pane, async () => {
    const ok = await okColor(pane);
    const o = await overlays(pane);
    const row = o['C!'];
    expect(row?.content.classes.includes(TINT)).toBe(false);
    if (reviewed) expect(row && hasRail(row.margin, ok)).toBe(true);
    else expect(Object.values(o).filter((r) => hasRail(r.margin, ok)).length).toBe(0);
    expect(row?.content.background).toBe(ADDED);
  });

export const expectAddedFileStyles = (pane: UiLocator) =>
  webOnly(pane, async () => {
    // Monaco also marks the empty line after the final newline.
    await expect(pane.locator(part('diff-line-insert'))).toHaveCount(4);
    const ok = await okColor(pane);
    const o = await overlays(pane);
    const lines = ['one', 'two', 'three'].map((n) => o[n]);
    expect(
      lines.every(
        (r) => r?.content.classes.includes('line-insert') && !r.content.classes.includes(TINT),
      ),
    ).toBe(true);
    expect(new Set(lines.map((r) => r?.content.background)).size).toBe(1);
    expect(lines.map((r) => r && hasRail(r.margin, ok))).toEqual([true, true, false]);
  });

/** The hunk mark's `data-state`, an attribute a native mark cannot carry. */
export const expectMarkState = (mark: UiLocator, state: 'reviewed' | 'actionable') =>
  webOnly(mark, async () => {
    await expect(mark).toHaveAttribute('data-state', state);
  });
