import type { Locator, Page } from '@playwright/test';

/**
 * The raw CSS behind `gridCell()`; `data-row` is on the `.slick-row`, so the selector scopes to the
 * row ancestor.
 */
export function gridCellSelector(row: number, column: string): string {
  return `[data-testid="data-grid"] [data-testid="grid-row"][data-row="${row}"] [data-testid="grid-cell"][data-column="${column}"]`;
}

export function gridCell(page: Page, row: number, column: string): Locator {
  return page.locator(gridCellSelector(row, column));
}

export async function cellText(page: Page, row: number, column: string): Promise<string> {
  return (await gridCell(page, row, column)).innerText();
}

export function gutterCell(page: Page, row: number): Locator {
  return page.locator(
    `[data-testid="data-grid"] .slick-row[data-row="${row}"] [data-testid="grid-gutter-cell"]`,
  );
}

export function rightViewport(page: Page): Locator {
  return page.locator('[data-testid="data-grid"] .slick-viewport');
}

export function headerCell(page: Page, column: string): Locator {
  return page.locator(`[data-testid="grid-header-cell"][data-column="${column}"]`);
}

export async function headerNames(page: Page): Promise<string[]> {
  return page
    .locator('[data-testid="grid-header-cell"]')
    .evaluateAll((els) => els.map((el) => el.getAttribute('data-column') ?? ''));
}

export function gridRow(page: Page, row: number): Locator {
  return page.locator(`[data-testid="grid-row"][data-row="${row}"]`);
}

export function cellNavButton(page: Page, row: number, column: string): Locator {
  return gridCell(page, row, column).locator('[data-testid="cell-nav-button"]');
}

/** A cell's nav button appears only while it carries `.selected`: select it first. */
export async function clickCellNav(page: Page, row: number, column: string): Promise<void> {
  await gridCell(page, row, column).click();
  await cellNavButton(page, row, column).click();
}

export function fkPreview(page: Page): Locator {
  return page.locator('[data-testid="fk-preview"]');
}

export function insertRow(page: Page): Locator {
  return page.locator('[data-testid="grid-row-insert"]');
}

export const GRID_SCROLLER_SELECTOR = '[data-testid="data-grid"] .slick-viewport';

export function gridScroller(page: Page): Locator {
  return page.locator(GRID_SCROLLER_SELECTOR);
}

export function sortIndicators(page: Page): Locator {
  return page.locator('.slick-sort-indicator-asc, .slick-sort-indicator-desc');
}

export function nullMarker(cell: Locator): Locator {
  return cell.locator(':scope.cell-null, :scope .cell-null');
}

/**
 * Scrolls by `deltaPx`, then counts DOM mutations after quiescence; wait and measurement share one
 * `page.evaluate`.
 */
export function mutationsForScroll(
  viewport: Locator,
  deltaPx: number,
  opts?: { quietFrames?: number; timeoutMs?: number },
): Promise<number> {
  const quietFrames = opts?.quietFrames ?? 6;
  const timeoutMs = opts?.timeoutMs ?? 10_000;
  return viewport.evaluate(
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
