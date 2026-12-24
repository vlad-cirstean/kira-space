import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { part } from '@workbench/testing/ui/driver/parts';
import { webLocator } from '@workbench/testing/ui/webOnly';

/**
 * The raw CSS behind `gridCell()`; `data-row` is on the `.slick-row`, so the selector scopes to the
 * row ancestor.
 */
export function gridCellSelector(row: number, column: string): string {
  return `[data-testid="data-grid"] [data-testid="grid-row"][data-row="${row}"] [data-testid="grid-cell"][data-column="${column}"]`;
}

export function gridCell(page: UiPage, row: number, column: string): UiLocator {
  return page.locator(gridCellSelector(row, column));
}

export async function cellText(page: UiPage, row: number, column: string): Promise<string> {
  return (await gridCell(page, row, column)).innerText();
}

export function gutterCell(page: UiPage, row: number): UiLocator {
  return page.locator(
    // An insert row is a row too, under its own test id.
    `[data-testid="data-grid"] [data-testid^="grid-row"][data-row="${row}"] [data-testid="grid-gutter-cell"]`,
  );
}

export function rightViewport(page: UiPage): UiLocator {
  return page.locator(`[data-testid="data-grid"] ${part('grid-viewport')}`);
}

export function headerCell(page: UiPage, column: string): UiLocator {
  return page.locator(`[data-testid="grid-header-cell"][data-column="${column}"]`);
}

export async function headerNames(page: UiPage): Promise<string[]> {
  const cells = await page.locator('[data-testid="grid-header-cell"]').all();
  return Promise.all(cells.map(async (cell) => (await cell.getAttribute('data-column')) ?? ''));
}

export function gridRow(page: UiPage, row: number): UiLocator {
  return page.locator(`[data-testid="grid-row"][data-row="${row}"]`);
}

export function cellNavButton(page: UiPage, row: number, column: string): UiLocator {
  return gridCell(page, row, column).locator('[data-testid="cell-nav-button"]');
}

/** A cell's nav button appears only while it carries `.selected`: select it first. */
export async function clickCellNav(page: UiPage, row: number, column: string): Promise<void> {
  await gridCell(page, row, column).click();
  await cellNavButton(page, row, column).click();
}

export function fkPreview(page: UiPage): UiLocator {
  return page.locator('[data-testid="fk-preview"]');
}

export function insertRow(page: UiPage): UiLocator {
  return page.locator('[data-testid="grid-row-insert"]');
}

export const GRID_SCROLLER_SELECTOR = `[data-testid="data-grid"] ${part('grid-viewport')}`;

export function gridScroller(page: UiPage): UiLocator {
  return page.locator(`[data-testid="data-grid"] ${part('grid-viewport')}`);
}

export function sortIndicators(page: UiPage): UiLocator {
  return page.locator(`${part('grid-sort-asc')}, ${part('grid-sort-desc')}`);
}

export function nullMarker(cell: UiLocator): UiLocator {
  return cell.locator(`:scope${part('grid-null')}, :scope ${part('grid-null')}`);
}

/**
 * Scrolls by `deltaPx`, then counts DOM mutations after quiescence; wait and measurement share one
 * `page.evaluate`.
 */
export function mutationsForScroll(
  viewport: UiLocator,
  deltaPx: number,
  opts?: { quietFrames?: number; timeoutMs?: number },
): Promise<number> {
  const quietFrames = opts?.quietFrames ?? 6;
  const timeoutMs = opts?.timeoutMs ?? 10_000;
  return webLocator(viewport).evaluate(
    async (el, { deltaPx, quietFrames, timeoutMs }) => {
      const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

      await new Promise<void>((resolve, reject) => {
        const deadline = Date.now() + timeoutMs;
        let clean = 0;
        const settleObserver = new MutationObserver(() => {
          clean = 0;
        });
        settleObserver.observe(el, { childList: true, subtree: true, attributes: true });
        const tick = () => {
          if (clean >= quietFrames) {
            settleObserver.disconnect();
            resolve();
            return;
          }
          if (Date.now() > deadline) {
            settleObserver.disconnect();
            reject(new Error(`mutationsForScroll: grid never went quiet within ${timeoutMs}ms`));
            return;
          }
          clean += 1;
          void frame().then(tick);
        };
        void frame().then(tick);
      });

      let count = 0;
      const measureObserver = new MutationObserver((records) => {
        count += records.length;
      });
      measureObserver.observe(el, { childList: true, subtree: true, attributes: true });
      el.scrollTop += deltaPx;
      await frame();
      await frame();
      measureObserver.disconnect();
      return count;
    },
    { deltaPx, quietFrames, timeoutMs },
  );
}
