/** Parts of the screen a spec must reach that have no test id on web: one name, the web selector
 * and the GPUI mark's test id. Add an entry here, never a class selector in a spec. */
export interface UiPart {
  readonly web: string;
  readonly mark: string;
}

export const PARTS = {
  'grid-viewport': { web: '.slick-viewport', mark: 'grid-viewport' },
  'grid-row': { web: '.slick-row', mark: 'grid-row' },
  'grid-cell': { web: '.slick-cell', mark: 'grid-cell' },
} as const satisfies Record<string, UiPart>;

export type UiPartName = keyof typeof PARTS;

let marked = false;

/** For the driver fixtures only: selectors then name marks. One run has one driver. */
export function selectMarkParts(): void {
  marked = true;
}

/** A CSS selector for the part, safe to compose: `${part('grid-row')}[data-row="3"]`. */
export const part = (name: UiPartName): string =>
  marked ? `[data-testid="${PARTS[name].mark}"]` : PARTS[name].web;
