/** Parts of the screen a spec must reach that have no test id: one name, the mark's test id and
 * what narrows it. Add an entry here, never a class selector in a spec. */
interface UiPart {
  /** The mark's test id. Absent for a state that marks of several kinds carry. */
  readonly mark?: string;
  /** Attribute selectors that narrow the mark, or name the state alone. */
  readonly attr?: string;
}

const PARTS = {
  'grid-viewport': { mark: 'grid-viewport' },
  'grid-row': { mark: 'grid-row' },
  'grid-cell': { mark: 'grid-cell' },
  'grid-viewport-left': {
    mark: 'grid-viewport',
    attr: '[data-pane="top"]',
  },
  'app-root': { mark: 'app-root' },
  'estimate-row': { mark: 'ade-row-est' },
  'grid-viewport-top': {
    mark: 'grid-viewport',
    attr: '[data-pane="top"]',
  },
  'grid-canvas': { mark: 'grid-canvas' },
  'grid-header-column': { mark: 'grid-header-column' },
  'grid-column-name': { mark: 'grid-column-name' },
  'grid-resize-handle': { mark: 'grid-resize-handle' },
  'grid-sort-asc': { mark: 'grid-sort-asc' },
  'grid-sort-desc': { mark: 'grid-sort-desc' },
  'grid-null': { mark: 'grid-null' },
  // A console result grid marks its cells apart from a data grid's.
  'grid-cell-selected': {
    attr: ':is([data-testid="grid-cell"], [data-testid="console-result-cell"])[data-selected="true"]',
  },
  'grid-cell-date': {
    mark: 'grid-cell',
    attr: '[data-kind="date"]',
  },
  'grid-cell-message': {
    mark: 'grid-cell',
    attr: '[data-kind="message"]',
  },
  'grid-cell-sha': {
    mark: 'grid-cell',
    attr: '[data-kind="sha"]',
  },
  'grid-gutter': { mark: 'grid-gutter-cell' },
  'grid-cell-active': {
    mark: 'grid-cell',
    attr: '[data-active="true"]',
  },
  editor: { mark: 'editor' },
  'editor-host': { mark: 'editor-host' },
  'diff-editor': { mark: 'diff-editor' },
  'editor-lines': { mark: 'editor-lines' },
  'editor-line': { mark: 'editor-line' },
  'editor-margin': { mark: 'editor-margin' },
  'editor-line-numbers': { mark: 'editor-line-numbers' },
  'editor-hover': { mark: 'editor-hover' },
  'suggest-widget': { mark: 'suggest-widget' },
  'find-widget': { mark: 'find-widget' },
  'editor-list-row': { mark: 'editor-list-row' },
  'editor-squiggly-error': { mark: 'editor-squiggly-error' },
  'editor-squiggly-warning': { mark: 'editor-squiggly-warning' },
  'diff-line-insert': { attr: '[data-diff="insert"]' },
  'diff-line-delete': { attr: '[data-diff="delete"]' },
  'diff-char-delete': { mark: 'diff-char-delete' },
  'diff-hidden-lines': { mark: 'diff-hidden-lines' },
  'editor-find-current': { mark: 'editor-find-current' },
  'editor-find-match': { mark: 'editor-find-match' },
  'editor-var': { mark: 'editor-var' },
  'editor-var-unknown': { mark: 'editor-var-unknown' },
  'editor-var-secret': { mark: 'editor-var-secret' },
  'editor-kept': { mark: 'editor-kept' },
  'editor-blame': { mark: 'editor-blame' },
  'review-line-number-comment': {
    mark: 'review-line-number-comment',
  },
  'review-line-number-added': { mark: 'review-line-number-added' },
  'review-line-reviewed': { mark: 'review-line-reviewed' },
  'diff-line-removed': { mark: 'diff-line-removed' },
  'completion-list': { mark: 'completion-list' },
  'rich-editor': { mark: 'rich-editor' },
  terminal: { mark: 'terminal' },
  'terminal-rows': { mark: 'terminal-rows' },
  'terminal-screen': { mark: 'terminal-screen' },
  'terminal-input': { mark: 'terminal-input' },
  'terminal-row': { mark: 'terminal-row' },
  'tree-list': { mark: 'tree-list' },
  'status-dot': { mark: 'status-dot' },
  'menu-label': { mark: 'menu-label' },
  'title-drag': { mark: 'title-drag' },
  'window-title': { mark: 'window-title' },
  'diff-modified': { mark: 'diff-modified' },
  'diff-sash': { mark: 'diff-sash' },
  'graph-edge': { mark: 'graph-edge' },
  'graph-edge-solid': {
    mark: 'graph-edge',
    attr: '[data-dashed="false"]',
  },
  'graph-edge-dashed': {
    mark: 'graph-edge',
    attr: '[data-dashed="true"]',
  },
  // One mark for a node's halo, dot and rings.
  'graph-node': { mark: 'graph-node' },
  'text-mark': { mark: 'text-mark' },
  'error-tone': { mark: 'error-tone' },
  'proof-step-text': { mark: 'proof-step-text' },
  'proof-summary-text': { mark: 'proof-summary-text' },
  'editor-margin-area': { mark: 'editor-margin-area' },
  'editor-token': { mark: 'editor-token' },
  'diff-original': { mark: 'diff-original' },
  'repo-head': { mark: 'repo-head' },
  'worktree-badge': { mark: 'worktree-badge' },
  'multi-diff-path-dir': { mark: 'multi-diff-path-dir' },
  'tree-node-icon': { mark: 'tree-node-icon' },
  'diff-hidden-link': { mark: 'diff-hidden-link' },
  'editor-glyph-margin': { mark: 'editor-glyph-margin' },
  'checkbox-mixed-mark': { mark: 'checkbox-mixed-mark' },
  'icon-svg': { mark: 'icon-svg' },
  'grid-select-all-active': {
    mark: 'grid-host',
    attr: '[data-select-all="true"]',
  },
  'grid-focus': { mark: 'grid-focus' },
  'grid-header-key': { mark: 'grid-header-key' },
  'grid-header-key-fk': {
    mark: 'grid-header-key',
    attr: '[data-fk="true"]',
  },
  'grid-search-match-current': { mark: 'grid-search-match-current' },
  'grid-search-match': { mark: 'grid-search-match' },
  'kind-icon': { mark: 'kind-icon' },
  'response-body': { mark: 'response-body' },
  'diagram-svg': { mark: 'diagram-svg' },
  'diagram-bar': { mark: 'diagram-bar' },
  'diagram-slice': { mark: 'diagram-slice' },
  'diagram-label': { mark: 'diagram-label' },
  'rich-image': { mark: 'rich-image' },
  'rich-bold': { mark: 'rich-bold' },
  'cached-note': { mark: 'cached-note' },
  'object-checkbox-label': { mark: 'object-checkbox-label' },
  'record-cell': { mark: 'record-cell' },
  'side-empty': { mark: 'side-empty' },
  'highlight-overlay': { mark: 'highlight-overlay' },
  'url-field': { mark: 'url-field' },
  'field-box': { mark: 'field-box' },
  'response-status-row': { mark: 'response-status-row' },
  'grpc-target-field': { mark: 'grpc-target-field' },
  'truncated-text': { mark: 'truncated-text' },
  'popover-text': { mark: 'popover-text' },
  'colorized-token': { mark: 'colorized-token' },
  'hue-icon-sky': { mark: 'hue-icon-sky' },
  'field-label': { mark: 'field-label' },
  'field-sr-label': { mark: 'field-sr-label' },
  'field-term-icon': { mark: 'field-term-icon' },
  'tree-label': { mark: 'tree-label' },
  'tab-title': { mark: 'tab-title' },
  'request-splitter': { mark: 'request-splitter' },
  'exec-action-words': {
    mark: 'exec-action-words',
  },
  'workbench-shell': { mark: 'workbench-shell' },
  'editor-token-span': { mark: 'editor-token' },
  'grid-host': { mark: 'grid-host' },
  'editor-token-any': { mark: 'editor-token' },
  'suggest-row-main': { mark: 'suggest-row-main' },
  'native-datetime-input': { mark: 'native-datetime-input' },
  'editor-native-input': { mark: 'editor-native-input' },
  'ansi-span': { mark: 'ansi-span' },
  'api-approval-token': { mark: 'api-approval-token' },
  'method-label': { mark: 'method-label' },
  'find-input': { mark: 'editor-find-input' },
  'find-replace-input': {
    mark: 'editor-find-replace-input',
  },
  'find-replace-one': {
    mark: 'editor-find-replace-one',
  },
  'find-replace-all': {
    mark: 'editor-find-replace-all',
  },
  'editor-blame-hit': { mark: 'editor-blame-hit' },
  'editor-blame-card': { attr: '[data-slot="tooltip-content"]' },
  'find-widget-open': {
    mark: 'find-widget',
    attr: '[data-visible="true"]',
  },
  'editor-line-number-active': {
    mark: 'editor-line-numbers',
    attr: '[data-active="true"]',
  },
  spinning: { mark: 'icon', attr: '[data-spinning="true"]' },
  'lucide-icon': { mark: 'lucide-icon' },
  'editor-background': { mark: 'editor-background' },
  'filter-label': { mark: 'filter-label' },
  'console-input': { mark: 'console-input' },
  // A select, not a toggle group.
  'select-control': { attr: '[role="combobox"]' },
  'swatch-none': { attr: '[data-class="swatch-none"]' },
} as const satisfies Record<string, UiPart>;

export type UiPartName = keyof typeof PARTS;

/** A CSS selector for the part, safe to compose: `${part('grid-row')}[data-row="3"]`. */
export function part(name: UiPartName): string {
  const { mark, attr = '' }: UiPart = PARTS[name];
  return mark ? `[data-testid="${mark}"]${attr}` : attr;
}

/** A codicon, any of them without `name`. */
export function codicon(name?: string): string {
  return name ? `[data-testid="icon"][data-icon="${name}"]` : '[data-testid="icon"]';
}
