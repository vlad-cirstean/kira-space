/** Parts of the screen a spec must reach that have no test id on web: one name, the web selector
 * and the GPUI mark's test id. Add an entry here, never a class selector in a spec. */
export interface UiPart {
  readonly web: string;
  /** The mark's test id. Absent for a state that marks of several kinds carry. */
  readonly mark?: string;
  /** Narrows the mark, for a web selector that also names a state. */
  readonly attr?: string;
}

const PARTS = {
  'grid-viewport': { web: '.slick-viewport', mark: 'grid-viewport' },
  'grid-row': { web: '.slick-row', mark: 'grid-row' },
  'grid-cell': { web: '.slick-cell', mark: 'grid-cell' },
  'grid-viewport-left': {
    web: '.slick-viewport-top.slick-viewport-left',
    mark: 'grid-viewport',
    attr: '[data-pane="top"]',
  },
  'app-root': { web: '#app', mark: 'app-root' },
  'estimate-row': { web: '[id^="ade-row-est-"]', mark: 'ade-row-est' },
  'grid-viewport-top': {
    web: '.slick-viewport-top',
    mark: 'grid-viewport',
    attr: '[data-pane="top"]',
  },
  'grid-canvas': { web: '.grid-canvas', mark: 'grid-canvas' },
  'grid-header-column': { web: '.slick-header-column', mark: 'grid-header-column' },
  'grid-column-name': { web: '.slick-column-name', mark: 'grid-column-name' },
  'grid-resize-handle': { web: '.slick-resizable-handle', mark: 'grid-resize-handle' },
  'grid-sort-asc': { web: '.slick-sort-indicator-asc', mark: 'grid-sort-asc' },
  'grid-sort-desc': { web: '.slick-sort-indicator-desc', mark: 'grid-sort-desc' },
  'grid-null': { web: '.cell-null', mark: 'grid-null' },
  // A console result grid marks its cells apart from a data grid's.
  'grid-cell-selected': {
    web: '.kira-cell-selected',
    attr: ':is([data-testid="grid-cell"], [data-testid="console-result-cell"])[data-selected="true"]',
  },
  'grid-cell-date': {
    web: '.kira-cell-date',
    mark: 'grid-cell',
    attr: '[data-kind="date"]',
  },
  'grid-cell-message': {
    web: '.kira-cell-message',
    mark: 'grid-cell',
    attr: '[data-kind="message"]',
  },
  'grid-cell-sha': {
    web: '.kira-cell-sha',
    mark: 'grid-cell',
    attr: '[data-kind="sha"]',
  },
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
  'diff-line-insert': { web: '.line-insert', attr: '[data-diff="insert"]' },
  'diff-line-delete': { web: '.line-delete', attr: '[data-diff="delete"]' },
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
  'diff-sash': { web: '.monaco-diff-editor > .monaco-sash', mark: 'diff-sash' },
  'graph-edge': { web: 'path', mark: 'graph-edge' },
  'graph-edge-solid': {
    web: 'path:not([stroke-dasharray])',
    mark: 'graph-edge',
    attr: '[data-dashed="false"]',
  },
  'graph-edge-dashed': {
    web: 'path[stroke-dasharray]',
    mark: 'graph-edge',
    attr: '[data-dashed="true"]',
  },
  // The web draws a node as concentric circles (halo, dot, rings); GPUI marks it once.
  'graph-node': { web: 'circle:first-of-type', mark: 'graph-node' },
  'text-mark': { web: 'mark', mark: 'text-mark' },
  'error-tone': { web: '.text-error', mark: 'error-tone' },
  'proof-step-text': { web: 'span.select-text', mark: 'proof-step-text' },
  'proof-summary-text': { web: 'p.select-text', mark: 'proof-summary-text' },
  'editor-margin-area': { web: '.margin', mark: 'editor-margin-area' },
  'editor-token': { web: 'span[class^="mtk"]', mark: 'editor-token' },
  'diff-original': { web: '.editor.original', mark: 'diff-original' },
  'repo-head': { web: '.repo-head', mark: 'repo-head' },
  'worktree-badge': { web: '.worktree-badge', mark: 'worktree-badge' },
  'multi-diff-path-dir': { web: '.path-dir', mark: 'multi-diff-path-dir' },
  'tree-node-icon': { web: '.node-icon', mark: 'tree-node-icon' },
  'diff-hidden-link': { web: 'a', mark: 'diff-hidden-link' },
  'editor-glyph-margin': { web: '.glyph-margin', mark: 'editor-glyph-margin' },
  'checkbox-mixed-mark': { web: 'svg.lucide-minus', mark: 'checkbox-mixed-mark' },
  'icon-svg': { web: 'svg', mark: 'icon-svg' },
  'grid-select-all-active': {
    web: '.slick-grid-host.kira-select-all',
    mark: 'grid-host',
    attr: '[data-select-all="true"]',
  },
  'grid-focus': { web: '.kira-sg > [tabindex="0"]', mark: 'grid-focus' },
  'grid-header-key': { web: '.header-key', mark: 'grid-header-key' },
  'grid-header-key-fk': {
    web: '.header-key.is-fk',
    mark: 'grid-header-key',
    attr: '[data-fk="true"]',
  },
  'grid-search-match-current': { web: '.search-match-current', mark: 'grid-search-match-current' },
  'grid-search-match': { web: '.search-match', mark: 'grid-search-match' },
  'kind-icon': { web: 'svg.icon', mark: 'kind-icon' },
  'response-body': { web: '.response-body', mark: 'response-body' },
  'diagram-svg': { web: 'svg', mark: 'diagram-svg' },
  'diagram-bar': { web: 'svg g[class^="bar-plot"] rect', mark: 'diagram-bar' },
  'diagram-slice': { web: 'svg path.pieCircle', mark: 'diagram-slice' },
  'diagram-label': { web: 'svg text', mark: 'diagram-label' },
  'rich-image': { web: 'img', mark: 'rich-image' },
  'rich-bold': { web: 'b', mark: 'rich-bold' },
  'cached-note': { web: '.cached-note', mark: 'cached-note' },
  'object-checkbox-label': { web: '.object-checkbox-label', mark: 'object-checkbox-label' },
  'record-cell': { web: '.cell', mark: 'record-cell' },
  'side-empty': { web: '.side-empty', mark: 'side-empty' },
  'highlight-overlay': { web: '.highlight-overlay', mark: 'highlight-overlay' },
  'url-field': { web: '.url-field', mark: 'url-field' },
  'field-box': { web: '.p-input', mark: 'field-box' },
  'response-status-row': { web: '.response-status-row', mark: 'response-status-row' },
  'grpc-target-field': { web: '.grpc-target-field', mark: 'grpc-target-field' },
  'truncated-text': { web: 'span.truncate', mark: 'truncated-text' },
  'popover-text': { web: 'pre', mark: 'popover-text' },
  'colorized-token': { web: 'span', mark: 'colorized-token' },
  'hue-icon-sky': { web: '.text-hue-sky', mark: 'hue-icon-sky' },
  'field-label': { web: 'label', mark: 'field-label' },
  'field-sr-label': { web: 'dt .sr-only', mark: 'field-sr-label' },
  'field-term-icon': { web: 'dt .codicon', mark: 'field-term-icon' },
  'tree-label': { web: '.label', mark: 'tree-label' },
  'tab-title': { web: '.tab-title', mark: 'tab-title' },
  'request-splitter': { web: '.request-splitter', mark: 'request-splitter' },
  'exec-action-words': {
    web: ':is([data-testid$="-field-action"] > .font-data)',
    mark: 'exec-action-words',
  },
  'workbench-shell': { web: '.workbench-shell', mark: 'workbench-shell' },
  'editor-token-span': { web: 'span', mark: 'editor-token' },
  'grid-host': { web: '.slick-grid-host', mark: 'grid-host' },
  'editor-token-any': { web: 'span[class*="mtk"]', mark: 'editor-token' },
  'suggest-row-main': { web: '.main', mark: 'suggest-row-main' },
  'native-datetime-input': { web: 'input[type="datetime-local"]', mark: 'native-datetime-input' },
  'editor-native-input': { web: 'textarea.inputarea', mark: 'editor-native-input' },
  'ansi-span': { web: 'span', mark: 'ansi-span' },
  'api-approval-token': { web: 'span', mark: 'api-approval-token' },
  'method-label': { web: '.method', mark: 'method-label' },
  'find-input': { web: '.find-widget .find-part textarea', mark: 'editor-find-input' },
  'find-replace-input': {
    web: '.find-widget .replace-part textarea',
    mark: 'editor-find-replace-input',
  },
  'find-replace-one': {
    web: '.find-widget .codicon-find-replace',
    mark: 'editor-find-replace-one',
  },
  'find-replace-all': {
    web: '.find-widget .codicon-find-replace-all',
    mark: 'editor-find-replace-all',
  },
  'editor-blame-hit': { web: '.kira-blame-inline', mark: 'editor-blame-hit' },
  'editor-blame-card': { web: '.monaco-hover:not(.hidden)', attr: '[data-slot="tooltip-content"]' },
  'find-widget-open': {
    web: '.find-widget.visible',
    mark: 'find-widget',
    attr: '[data-visible="true"]',
  },
  'editor-line-number-active': {
    web: '.line-numbers.active-line-number',
    mark: 'editor-line-numbers',
    attr: '[data-active="true"]',
  },
  spinning: { web: '[data-spinning="true"]', mark: 'icon', attr: '[data-spinning="true"]' },
  'lucide-icon': { web: 'svg.lucide', mark: 'lucide-icon' },
  'editor-background': { web: '.monaco-editor-background', mark: 'editor-background' },
  'filter-label': { web: 'span', mark: 'filter-label' },
  'console-input': { web: 'textarea', mark: 'console-input' },
  // A select, not a toggle group.
  'select-control': { web: ':is(select)', attr: '[role="combobox"]' },
  'swatch-none': { web: '.swatch-none', attr: '[data-class="swatch-none"]' },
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
  if (!marked) return web;
  return mark ? `[data-testid="${mark}"]${attr}` : attr;
}

/** A codicon, any of them without `name`. */
export function codicon(name?: string): string {
  if (!marked) return name ? `.codicon-${name}` : '.codicon';
  return name ? `[data-testid="icon"][data-icon="${name}"]` : '[data-testid="icon"]';
}

/** The class-only parts whose web selector names them well enough to find by itself: the look
 * compare marks a DOM element by these. */
export const lookParts = (): { web: string; mark: string }[] =>
  Object.values(PARTS).flatMap((entry: UiPart) =>
    entry.mark && !isGeneric(entry.web) ? [{ web: entry.web, mark: entry.mark }] : [],
  );

// Tags, layout utilities and paths match elements all over a window, not only the part meant.
const isGeneric = (web: string): boolean =>
  !/[.#[]/.test(web) || web.startsWith('path') || web === '.flex-1' || web === 'span.truncate';

/** Test ids GPUI marks where web has no selector of its own: the compare looks through them. */
export const genericMarks = (): ReadonlySet<string> => {
  const found = new Set<string>(lookParts().map((entry) => entry.mark));
  return new Set(
    Object.values(PARTS).flatMap((entry: UiPart) =>
      entry.mark && isGeneric(entry.web) && !found.has(entry.mark) ? [entry.mark] : [],
    ),
  );
};
