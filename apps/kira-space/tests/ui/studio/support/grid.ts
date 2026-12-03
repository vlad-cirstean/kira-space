import type { Locator, Page } from '@playwright/test';

/** The raw CSS string behind `gridCell()`, for call sites that need a selector string, not a `Locator`. `data-row` is written on the `.slick-row`, never on the cell, so the selector scopes to the row ancestor. */
export function gridCellSelector(row: number, column: string): string {
  return `[data-testid="data-grid"] [data-testid="grid-row"][data-row="${row}"] [data-testid="grid-cell"][data-column="${column}"]`;
}

/** A data cell: a page row plus a display column name. */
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

/** The FK/PK nav button for one cell: the single host-owned button, moved into the cell on hover/selection. */
export function cellNavButton(page: Page, row: number, column: string): Locator {
  return gridCell(page, row, column).locator('[data-testid="cell-nav-button"]');
}

/** A cell's nav button appears only while the cell carries `.selected`: select it first, as a user's click would. */
export async function clickCellNav(page: Page, row: number, column: string): Promise<void> {
  await gridCell(page, row, column).click();
  await cellNavButton(page, row, column).click();
}

/** The FK-cell preview popover; a sibling of `cellNavButton`, not nested under it (the popover is not scoped to a cell's DOM once open). */
export function fkPreview(page: Page): Locator {
  return page.locator('[data-testid="fk-preview"]');
}

export function insertRow(page: Page): Locator {
  return page.locator('[data-testid="grid-row-insert"]');
}

/** The element that scrolls: the host `data-grid` div never does; SlickGrid owns `.slick-viewport`. */
export const GRID_SCROLLER_SELECTOR = '[data-testid="data-grid"] .slick-viewport';

export function gridScroller(page: Page): Locator {
  return page.locator(GRID_SCROLLER_SELECTOR);
}

/** The sort chevron over a sorted column's header, created only once a column is sorted. */
export function sortIndicators(page: Page): Locator {
  return page.locator('.slick-sort-indicator-asc, .slick-sort-indicator-desc');
}

/** A NULL cell's `.cell-null` marker: SlickGrid folds the class onto the cell node (the formatter's `addClasses`), like `.cell-truncated`. */
export function nullMarker(cell: Locator): Locator {
  return cell.locator(':scope.cell-null, :scope .cell-null');
}

/** `viewport.scrollTop += deltaPx`, then counts the DOM mutations that follow, after waiting for quiescence (no MutationObserver records across `quietFrames` frames, default 6). The wait and the measurement share one `page.evaluate`, so no catch-up render can slip in unobserved; throws if the grid never goes quiet within `timeoutMs` (default 10_000). */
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
