/** Parts of the screen a spec must reach that have no test id on web: one name, the web selector
 * and the GPUI mark's test id. Add an entry here, never a class selector in a spec. */
export interface UiPart {
  readonly web: string;
  readonly mark: string;
  /** Narrows the mark, for a web selector that also names a state. */
  readonly attr?: string;
}

export const PARTS = {
  'grid-viewport': { web: '.slick-viewport', mark: 'grid-viewport' },
  'grid-row': { web: '.slick-row', mark: 'grid-row' },
  'grid-cell': { web: '.slick-cell', mark: 'grid-cell' },
  'grid-viewport-top': { web: '.slick-viewport-top', mark: 'grid-viewport-top' },
  'grid-canvas': { web: '.grid-canvas', mark: 'grid-canvas' },
  'grid-header-column': { web: '.slick-header-column', mark: 'grid-header-column' },
  'grid-column-name': { web: '.slick-column-name', mark: 'grid-column-name' },
  'grid-resize-handle': { web: '.slick-resizable-handle', mark: 'grid-resize-handle' },
  'grid-sort-asc': { web: '.slick-sort-indicator-asc', mark: 'grid-sort-asc' },
  'grid-sort-desc': { web: '.slick-sort-indicator-desc', mark: 'grid-sort-desc' },
  'grid-null': { web: '.cell-null', mark: 'grid-null' },
  'grid-cell-selected': { web: '.kira-cell-selected', mark: 'grid-cell-selected' },
  'grid-cell-date': { web: '.kira-cell-date', mark: 'grid-cell-date' },
  'grid-cell-message': { web: '.kira-cell-message', mark: 'grid-cell-message' },
  'grid-cell-sha': { web: '.kira-cell-sha', mark: 'grid-cell-sha' },
  'grid-gutter': { web: '.kira-gutter', mark: 'grid-gutter-cell' },
  'grid-cell-active': {
    web: '.slick-cell.active',
    mark: 'grid-cell',
    attr: '[data-active="true"]',
  },
  editor: { web: '.monaco-editor', mark: 'editor' },
  'editor-host': { web: '.monaco-host', mark: 'editor-host' },
  'diff-editor': { web: '.monaco-diff-editor', mark: 'diff-editor' },
  'editor-lines': { web: '.view-lines', mark: 'editor-lines' },
  'editor-line': { web: '.view-line', mark: 'editor-line' },
  'editor-margin': { web: '.margin-view-overlays', mark: 'editor-margin' },
  'editor-line-numbers': { web: '.line-numbers', mark: 'editor-line-numbers' },
  'editor-hover': { web: '.monaco-hover', mark: 'editor-hover' },
  'suggest-widget': { web: '.suggest-widget', mark: 'suggest-widget' },
  'find-widget': { web: '.find-widget', mark: 'find-widget' },
  'editor-list-row': { web: '.monaco-list-row', mark: 'editor-list-row' },
  'editor-squiggly-error': { web: '.squiggly-error', mark: 'editor-squiggly-error' },
  'editor-squiggly-warning': { web: '.squiggly-warning', mark: 'editor-squiggly-warning' },
  'diff-line-insert': { web: '.line-insert', mark: 'diff-line-insert' },
  'diff-line-delete': { web: '.line-delete', mark: 'diff-line-delete' },
  'diff-char-delete': { web: '.char-delete', mark: 'diff-char-delete' },
  'diff-hidden-lines': { web: '.diff-hidden-lines', mark: 'diff-hidden-lines' },
  'editor-find-current': { web: '.kira-ed-find-match-current', mark: 'editor-find-current' },
  'editor-find-match': { web: '.kira-ed-find-match', mark: 'editor-find-match' },
  'editor-var': { web: '.kira-ed-var', mark: 'editor-var' },
  'editor-var-unknown': { web: '.kira-ed-var-unknown', mark: 'editor-var-unknown' },
  'editor-var-secret': { web: '.kira-ed-var-secret', mark: 'editor-var-secret' },
  'editor-kept': { web: '.kira-ed-kept', mark: 'editor-kept' },
  'editor-blame': { web: '.kira-blame-inline', mark: 'editor-blame' },
  'review-line-number-comment': {
    web: '.kira-review-ln-comment',
    mark: 'review-line-number-comment',
  },
  'review-line-number-added': { web: '.kira-review-ln-add', mark: 'review-line-number-added' },
  'review-line-reviewed': { web: '.kira-review-line-reviewed', mark: 'review-line-reviewed' },
  'diff-line-removed': { web: '.kira-diff-line-removed', mark: 'diff-line-removed' },
  'completion-list': { web: '.autocomplete-suggestions', mark: 'completion-list' },
  'rich-editor': { web: '.ProseMirror', mark: 'rich-editor' },
  terminal: { web: '.xterm', mark: 'terminal' },
  'terminal-rows': { web: '.xterm-rows', mark: 'terminal-rows' },
  'terminal-screen': { web: '.xterm-screen', mark: 'terminal-screen' },
  'terminal-input': { web: '.xterm-helper-textarea', mark: 'terminal-input' },
  'terminal-row': { web: '.xterm-rows > div', mark: 'terminal-row' },
  'tree-list': { web: '.virtual-list', mark: 'tree-list' },
  'status-dot': { web: '.status-dot', mark: 'status-dot' },
  'menu-label': { web: '.flex-1', mark: 'menu-label' },
  'title-drag': { web: '.wails-drag', mark: 'title-drag' },
  'window-title': { web: 'span.font-medium', mark: 'window-title' },
  'diff-modified': { web: '.editor.modified', mark: 'diff-modified' },
} as const satisfies Record<string, UiPart>;

export type UiPartName = keyof typeof PARTS;

let marked = false;

/** For the driver fixtures only: selectors then name marks. One run has one driver. */
export function selectMarkParts(): void {
  marked = true;
}

/** A CSS selector for the part, safe to compose: `${part('grid-row')}[data-row="3"]`. */
export function part(name: UiPartName): string {
  const { web, mark, attr = '' }: UiPart = PARTS[name];
  return marked ? `[data-testid="${mark}"]${attr}` : web;
}
